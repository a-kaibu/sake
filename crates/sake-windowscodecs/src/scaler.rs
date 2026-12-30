//! 大きさの変換 (IWICBitmapScaler)。
//!
//! 全て Windows 実機 (guest/wicscaler.golden) で測った。
//! - 一度だけ初期化でき、断った初期化は何も残さない。知らない補間を断ったときだけは、答えるはずだった形式を GetPixelFormat が答える。
//! - 索引の源のパレットは初期化のときに写し、源の画素と解像度は後から読む。パレットは答えない。
//! - 源を一行ずつ読み、前の CopyPixels で読んだ行を使い回す ([`Held`]、guest/wicorder.golden)。
//! - JPEG の絵は、答えの大きさに足りる一番小さい 1/8・1/4・1/2 に縮めて読んでから計算する (guest/wicshrink.golden)。
//! - CopyPixels の拒み方は切り抜きと同じ。

pub(crate) use sake_windowscodecs_core::scaling::{Scaling, State};
use std::rc::Rc;

use sake_image::{Format, Held, Interpolation, ScaleRefused, Scaler, Shrink, Size};

use super::cases::WindowscodecsCase;
use super::foreign;
use super::transform::guest_source;
use super::converter::source_palette;
use super::loads::inked;
use super::frame;
use super::objects::{Halt, Object, given, object, object_mut, release, retain, settled, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::buffer::scaled;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, copy_palette, copy_pixels, sourced};
use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, EnumNumber, Span};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IWICBitmapScaler。並びは wincodec.h の宣言の順。
pub static IWICBITMAPSCALER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapScaler",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapScaler::Initialize", initialize)),
    ],
};

/// IWICBitmapScaler::Initialize。
///
/// # 契約
/// - 拒む: 大きさの変換でない物と、WIC の物でない源なら `End`。扱わない変換は `FloatScaler`・`HugeScaler` で止まる
/// - 後: 源の NULL は E_INVALIDARG、初期化していない源はその源の答え (大きさの変換なら WINCODEC_ERR_COMPONENTNOTFOUND)、0 の大きさは E_INVALIDARG、初期化した後は WINCODEC_ERR_WRONGSTATE、大きすぎれば桁あふれ、パレットの無い索引の源は WINCODEC_ERR_PALETTEUNAVAILABLE、知らない補間は E_INVALIDARG の順に断る。他は源の参照を持って S_OK @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まり、参照の数があふれれば止まる。断った初期化は何も残さない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Span, Span, EnumNumber)) -> Result<Reply, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, width, height, mode): (ComObject, ComObject, Span, Span, EnumNumber)) -> Result<Reply, End> {
    let target = Size { width: width.0, height: height.0 };
    // ゲストの作った源は、源に聞きながら初期化する。ゲームの流れの JPEG の絵は、Windows が変換の入口で縮めて解読するので、
    // 絵を読む物として扱い、写すときに流れを読む。
    if crate::source::streamed(ctx, under.0) != Some(sake_image::Container::Jpeg) && guest_source(ctx, under.0) {
        return match foreign::scale::start(ctx, this.0, under.0, target, mode.0) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(initialized(ctx, this.0, under.0, target, mode.0))
}

/// [`initialize`] の中身。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの
/// - 後: 大きさの変換は初期化した。CMYK の源なら最後のエラーは [`inked`] @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake::guests wiccmyk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まり、参照の数があふれれば止まる。断った初期化は何も残さない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Size, u32) -> Result<(), Halt>)]
fn initialized(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, target: Size, mode: u32) -> Result<(), Halt> {
    const API: &str = "IWICBitmapScaler::Initialize";
    let ready = match object(ctx, API, this)? {
        Object::Scaler(state) => state.ready().is_ok(),
        Object::GuestScaler(_) | Object::GuestDirectScaler(_) => true,
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestBitmap(_) => return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()),
    };
    given(Va::new(under))?;
    let facts = source::looked_up(ctx, API, under)?;
    if target.width == 0 || target.height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    if ready {
        return Err(Refusal::WrongState.into());
    }
    scaled(facts.format.bits(), target)?;
    let palette = source_palette(ctx, API, under, facts.format)?;
    let mode = interpolation(mode);
    let shrink = if frame::is_jpeg(ctx, under) && mode != Ok(Interpolation::HighQualityCubic) { Shrink::closest(facts.size, target) } else { Shrink::Whole };
    let direct = frame::transforms(ctx, under) && shrink.size(facts.size) == target;
    let known = match mode {
        Ok(known) => known,
        // 受けない補間は、下で断る。
        Err(Refusal::InvalidArgument) => Interpolation::Nearest,
        Err(refusal) => return Err(refusal.into()),
    };
    let scaler = Scaler::new(known, facts.format, palette.as_ref(), shrink.size(facts.size), target).map_err(|refused| scaler_case(API, refused))?;
    if facts.format == Format::Cmyk32 {
        inked(ctx)?;
    }
    if let Err(refused) = mode {
        *object_mut(ctx, API, this)? = Object::Scaler(State::Refused(scaler.format()));
        return Err(refused.into());
    }
    let kind = object(ctx, API, under)?.kind();
    let scaling = Scaling { source: under, kind, converts: scaler.format() != facts.format, shrink, scaler: Rc::new(scaler), direct, held: Held::default() };
    for held in scaling.holds() {
        retain(ctx, API, held)?;
    }
    *object_mut(ctx, API, this)? = Object::Scaler(State::Ready(scaling));
    Ok(())
}

/// 計算を作れない訳を、止まる訳にする。
///
/// # 契約
/// - 後: 単精度の答えは `FloatScaler`、大きすぎる辺は `HugeScaler` で止まる `Halt`、パレットの拒みは答え @kani(wic_scaler_refusals_stop)
pub(crate) fn scaler_case(api: &'static str, refused: ScaleRefused) -> Halt {
    let case = match refused {
        ScaleRefused::Conversion(refused) => return super::converter::refusal(refused).into(),
        ScaleRefused::FloatAnswer => WindowscodecsCase::FloatScaler,
        ScaleRefused::Extent => WindowscodecsCase::HugeScaler,
    };
    unsupported(api, case).into()
}

/// WICBitmapInterpolationMode の値の補間。
///
/// # 契約
/// - 拒む: 5 から 0x7ffffffc は `InvalidArgument` @kani(wic_interpolation_modes)
/// - 後: 0 から 4 は宣言の順、0x7ffffffd からは面積の平均 @kani(wic_interpolation_modes) @test(sake::guests wicscaler::the_default_host_matches_windows)
pub(crate) const fn interpolation(mode: u32) -> Result<Interpolation, Refusal> {
    match mode {
        0 => Ok(Interpolation::Nearest),
        1 => Ok(Interpolation::Linear),
        2 => Ok(Interpolation::Cubic),
        3 | 0x7FFF_FFFD.. => Ok(Interpolation::Fant),
        4 => Ok(Interpolation::HighQualityCubic),
        5..=0x7FFF_FFFC => Err(Refusal::InvalidArgument),
    }
}

#[cfg(kani)]
mod proofs;
