//! 切り抜き (IWICBitmapClipper) と向きの変換 (IWICBitmapFlipRotator)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden) で測った。どれも一度だけ初期化でき、断った初期化は何も残さない。

use sake_image::Turn;

use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use sake::win::step::Guest;
use sake_windowscodecs_core::turning::calls;
use super::cases::WindowscodecsCase;
use super::foreign;
pub(crate) use sake_windowscodecs_core::turning::{Turner, Turning};
use super::objects::{Halt, Object, given, object, object_mut, release, retain, settled, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, copy_palette, copy_pixels, sourced};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IWICBitmapClipper。並びは wincodec.h の宣言の順。
pub static IWICBITMAPCLIPPER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapClipper",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapClipper::Initialize", step(clipping) calls::InitializeClipper)),
    ],
};

/// IWICBitmapFlipRotator。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFLIPROTATOR: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFlipRotator",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFlipRotator::Initialize", flip_initialize)),
    ],
};

/// 源を、仮想関数の表を通して呼ぶか: ゲストの作った物か、その上に作った WIC の物 ([`source::reads_guest`])。
///
/// # 契約
/// - 後: NULL でなく、WIC の物の表に無いか、ゲストの作った源を読む物なら真 @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows)
pub(super) fn guest_source(ctx: &Ctx<'_, '_, Windowscodecs>, under: u32) -> bool {
    under != 0 && (ctx.dll().objects.kind_ref(under).is_none() || source::reads_guest(ctx, under))
}

/// IWICBitmapFlipRotator::Initialize。
///
/// # 契約
/// - 拒む: 向きの変換でない物なら `End`。ゲストの作った源は [`foreign::turn`] で尋ねる
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL は E_INVALIDARG、初期化していない源はその源の答え (切り抜きの他は、その源の参照を一つ持つ。もう一度初期化でき、そのとき古い参照は減らさない)。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, EnumNumber)) -> Result<Reply, End>)]
fn flip_initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, options): (ComObject, ComObject, EnumNumber)) -> Result<Reply, End> {
    // ゲームの流れの JPEG の絵は、Windows が変換の入口を通して読むので、絵を読む物として扱い、写すときに流れを読む。
    if crate::source::streamed(ctx, under.0) != Some(sake_image::Container::Jpeg) && guest_source(ctx, under.0) {
        const API: &str = "IWICBitmapFlipRotator::Initialize";
        return match object(ctx, API, this.0)? {
            Object::Turner(Turning::New | Turning::Refused(_)) => match foreign::turn(ctx, this.0, under.0, options.0) {
                Ok(reply) => Ok(reply),
                Err(halt) => settled(Err(halt)),
            },
            Object::Turner(Turning::Ready(_)) | Object::GuestTurner(_) | Object::GuestDirect(_) => settled(Err(Refusal::WrongState.into())),
            Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(API, WindowscodecsCase::NotWicObject)),
        };
    }
    settled(turned(ctx, this.0, under.0, options.0))
}

/// [`flip_initialize`] の中身。
///
/// # 契約
/// - 拒む: [`flip_initialize`] の拒むもの
/// - 後: 向きの変換は初期化した @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, u32) -> Result<(), Halt>)]
fn turned(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, options: u32) -> Result<(), Halt> {
    const API: &str = "IWICBitmapFlipRotator::Initialize";
    let Object::Turner(state) = object(ctx, API, this)? else { return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()) };
    if matches!(state, Turning::Ready(_)) {
        return Err(Refusal::WrongState.into());
    }
    given(Va::new(under))?;
    if let Err(refused) = source::looked_up(ctx, API, under) {
        if matches!(refused, Halt::Answer(_)) {
            let next = if object(ctx, API, under)?.kind() == Kind::Clipper {
                Turning::New
            } else {
                retain(ctx, API, under)?;
                Turning::Refused(under)
            };
            *object_mut(ctx, API, this)? = Object::Turner(next);
        }
        return Err(refused);
    }
    let turner = Turner { source: under, kind: object(ctx, API, under)?.kind(), turn: Turn::of_options(options) };
    for held in turner.holds() {
        retain(ctx, API, held)?;
    }
    *object_mut(ctx, API, this)? = Object::Turner(Turning::Ready(turner));
    Ok(())
}

/// 切り抜きの初期化の行が借りる状態。
fn clipping<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { objects: &mut windowscodecs.objects, guest: Guest::new(env, process) }
}
