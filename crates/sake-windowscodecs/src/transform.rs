//! 切り抜き (IWICBitmapClipper) と向きの変換 (IWICBitmapFlipRotator)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden) で測った。どれも一度だけ初期化でき、断った初期化は何も残さない。

use sake_save::Save;
use sake_image::{Rect, Turn};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::foreign;
use super::objects::{Halt, Object, add_ref, given, object, object_mut, query_interface, release, retain, settled};
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::rect;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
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
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapClipper::Initialize", clipper_initialize)),
    ],
};

/// IWICBitmapFlipRotator。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFLIPROTATOR: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFlipRotator",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFlipRotator::Initialize", flip_initialize)),
    ],
};

/// 初期化した切り抜き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Clipper {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(super) source: u32,
    /// 源の中の矩形。
    #[save(2)]
    pub(super) rect: Rect,
}

/// 初期化した向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Turner {
    /// 源。
    #[save(1)]
    pub(super) source: u32,
    /// 源の種類。
    #[save(2)]
    kind: Kind,
    /// 向き。
    #[save(3)]
    pub(super) turn: Turn,
}

/// 向きの変換の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Turning {
    /// 初期化の前。
    #[save(1)]
    New,
    /// 初期化していない源を断った後 (その源の参照を一つ持つ)。
    #[save(2)]
    Refused(#[save(1)] u32),
    /// 初期化した。
    #[save(3)]
    Ready(#[save(1)] Turner),
}

impl Turning {
    /// 初期化した中身。
    ///
    /// # 契約
    /// - 拒む: 初期化していなければ `NotInitialized`
    /// - 後: 初期化した中身を貸す @test(sake::guests wicconvert::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    pub(super) const fn ready(&self) -> Result<&Turner, Refusal> {
        match self {
            Turning::New | Turning::Refused(_) => Err(Refusal::NotInitialized),
            Turning::Ready(turner) => Ok(turner),
        }
    }

    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 断った源への参照は一つ、初期化した後は [`Kind::turner_holds`] の数の、源への参照 @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) fn holds(self) -> Vec<u32> {
        match self {
            Turning::New => Vec::new(),
            Turning::Refused(source) => vec![source],
            Turning::Ready(turner) => turner.holds(),
        }
    }
}

impl Turner {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: [`Kind::turner_holds`] の数の、源への参照 @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    fn holds(self) -> Vec<u32> {
        vec![self.source; self.kind.turner_holds(self.turn.swaps())]
    }
}

/// WICBitmapTransformFlipVertical。
const FLIP_VERTICAL: u32 = 16;

/// 源を、仮想関数の表を通して呼ぶか: ゲストの作った物か、その上に作った WIC の物 ([`source::reads_guest`])。
///
/// # 契約
/// - 後: NULL でなく、WIC の物の表に無いか、ゲストの作った源を読む物なら真 @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも
pub(super) fn guest_source(ctx: &Ctx<'_, '_, Windowscodecs>, under: u32) -> bool {
    under != 0 && (ctx.dll().objects.kind_ref(under).is_none() || source::reads_guest(ctx, under))
}

/// IWICBitmapClipper::Initialize。
///
/// # 契約
/// - 拒む: 切り抜きでない物なら `End`。矩形を読めなければ access violation。ゲストの作った源は [`foreign::clip`] で大きさを聞く
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源か矩形の NULL・空の矩形・はみ出す矩形は E_INVALIDARG。他は源の参照を一つ持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @kani(wic_rectangles_are_checked)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
fn clipper_initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, rect): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    if guest_source(ctx, under.0) {
        const API: &str = "IWICBitmapClipper::Initialize";
        return match object(ctx, API, this.0)? {
            Object::Clipper(None) => match given(rect).and_then(|()| foreign::clip(ctx, this.0, under.0, rect)) {
                Ok(reply) => Ok(reply),
                Err(halt) => settled(Err(halt)),
            },
            Object::Clipper(Some(_)) | Object::GuestClipper(_) => settled(Err(Refusal::WrongState.into())),
            Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(API, WindowscodecsCase::NotWicObject)),
        };
    }
    settled(clipped(ctx, this.0, under.0, rect))
}

/// [`clipper_initialize`] の中身。
///
/// # 契約
/// - 拒む: [`clipper_initialize`] の拒むもの
/// - 後: 切り抜きは初期化した @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Va) -> Result<(), Halt>)]
fn clipped(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, rect: Va) -> Result<(), Halt> {
    const API: &str = "IWICBitmapClipper::Initialize";
    let Object::Clipper(state) = object(ctx, API, this)? else { return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()) };
    if state.is_some() {
        return Err(Refusal::WrongState.into());
    }
    given(Va::new(under))?;
    given(rect)?;
    let size = source::outside(ctx, API, under)?.size;
    let rect = rect::clipped(source::words_at(ctx, rect, size)?, size)?;
    retain(ctx, API, under)?;
    *object_mut(ctx, API, this)? = Object::Clipper(Some(Clipper { source: under, rect }));
    Ok(())
}

/// IWICBitmapFlipRotator::Initialize。
///
/// # 契約
/// - 拒む: 向きの変換でない物なら `End`。ゲストの作った源は [`foreign::turn`] で尋ねる
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL は E_INVALIDARG、初期化していない源はその源の答え (切り抜きの他は、その源の参照を一つ持つ。もう一度初期化でき、そのとき古い参照は減らさない)。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, EnumNumber)) -> Result<Reply, End>)]
fn flip_initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, options): (ComObject, ComObject, EnumNumber)) -> Result<Reply, End> {
    // ゲームの流れの JPEG の絵を上下の反転でない向きの源にすると止まる (Windows は変換の入口を通る)。
    if options.0 != FLIP_VERTICAL && crate::source::streamed(ctx, under.0) == Some(sake_image::Container::Jpeg) {
        return Err(unsupported("IWICBitmapFlipRotator::Initialize", WindowscodecsCase::ForeignStream));
    }
    if guest_source(ctx, under.0) {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
