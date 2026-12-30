//! 切り抜き (IWICBitmapClipper) と向きの変換 (IWICBitmapFlipRotator)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden) で測った。どれも一度だけ初期化でき、断った初期化は何も残さない。


use sake_windowscodecs_core::object::releasing;
use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use sake::win::step::Guest;
use sake_windowscodecs_core::turning::{calls, rotating};
pub(crate) use sake_windowscodecs_core::turning::Turning;
use super::objects::{releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::source::{self, CopyPalette, CopyPixels, sourced};
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IWICBitmapClipper。並びは wincodec.h の宣言の順。
pub static IWICBITMAPCLIPPER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapClipper",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(counting) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", step(counting) CopyPixels)),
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
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(counting) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", step(counting) CopyPixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFlipRotator::Initialize", step(rotating) rotating::InitializeFlipRotator)),
    ],
};

/// 源を、仮想関数の表を通して呼ぶか: ゲストの作った物か、その上に作った WIC の物 ([`source::reads_guest`])。
///
/// # 契約
/// - 後: NULL でなく、WIC の物の表に無いか、ゲストの作った源を読む物なら真 @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows)
pub(super) fn guest_source(ctx: &Ctx<'_, '_, Windowscodecs>, under: u32) -> bool {
    under != 0 && (ctx.dll().objects.kind_ref(under).is_none() || source::reads_guest(ctx, under))
}

/// 向きの変換の初期化の行が借りる状態。
fn rotating<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> rotating::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    let Windowscodecs { objects, listed, .. } = windowscodecs;
    rotating::State { objects, listed, guest: Guest::new(env, process) }
}

/// 切り抜きの初期化の行が借りる状態。
fn clipping<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { objects: &mut windowscodecs.objects, guest: Guest::new(env, process) }
}
