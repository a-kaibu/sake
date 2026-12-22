//! 大きさの変換 (IWICBitmapScaler)。
//!
//! 全て Windows 実機 (guest/wicscaler.golden) で測った。
//! - 一度だけ初期化でき、断った初期化は何も残さない。知らない補間を断ったときだけは、答えるはずだった形式を GetPixelFormat が答える。
//! - 索引の源のパレットは初期化のときに写し、源の画素と解像度は後から読む。パレットは答えない。
//! - 三次の二つの補間は、前の CopyPixels の行の計算を使い回す ([`Before`])。
//! - JPEG の絵は、答えの大きさに足りる一番小さい 1/8・1/4・1/2 に縮めて読んでから計算する (guest/wicshrink.golden)。
//! - CopyPixels の拒み方は切り抜きと同じ。

use std::rc::Rc;

use sake_image::{Format, Interpolation, Rect, ScaleRefused, Scaler, Shrink, Size};

use super::cases::WindowscodecsCase;
use super::converter::source_palette;
use super::frame;
use super::objects::{Halt, Object, add_ref, given, object, object_mut, query_interface, release, retain, settled};
use super::rules::{self, Kind, Refusal};
use super::source::{self, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use super::Windowscodecs;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::{Interface, Slot};

/// IWICBitmapScaler。並びは wincodec.h の宣言の順。
pub static IWICBITMAPSCALER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapScaler",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapScaler::Initialize", initialize)),
    ],
};

/// 大きさの変換の状態。
#[derive(Clone, Debug)]
pub(in crate::win) enum State {
    /// 初期化の前。
    New,
    /// 知らない補間を断った後。形式だけは決まっている。
    Refused(Format),
    /// 初期化した。
    Ready(Scaling),
}

impl State {
    /// 初期化した中身。
    ///
    /// # 契約
    /// - 拒む: 初期化していなければ `NotInitialized`
    /// - 後: 初期化した中身を貸す @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    #[flux_rs::spec(fn(&Self) -> Result<&Scaling, Refusal>)]
    pub(super) const fn ready(&self) -> Result<&Scaling, Refusal> {
        match self {
            State::New | State::Refused(_) => Err(Refusal::NotInitialized),
            State::Ready(scaling) => Ok(scaling),
        }
    }

    /// GetPixelFormat の答える形式。
    ///
    /// # 契約
    /// - 拒む: 初期化の前なら `None`
    /// - 後: 決まった形式 @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<Format>)]
    pub(super) fn format(&self) -> Option<Format> {
        match self {
            State::New => None,
            State::Refused(format) => Some(*format),
            State::Ready(scaling) => Some(scaling.scaler.format()),
        }
    }
}

/// 前の CopyPixels が読んだ源の画素。
///
/// 三次の二つの補間は、Windows では前の CopyPixels の行の計算を使い回し、その間に変わった源の画素と混ぜる。混ぜ方は測っていないので、
/// 変わっていないことをここで確かめる。
#[derive(Clone, Debug)]
pub(super) enum Before {
    /// 使い回さない補間。
    Unused,
    /// まだ読んでいない。
    Nothing,
    /// 読んだ矩形と画素。
    Read(Rect, Rc<[u8]>),
}

/// 初期化した大きさの変換。
#[derive(Clone, Debug)]
pub(in crate::win) struct Scaling {
    /// 源。
    pub(super) source: u32,
    /// 源の種類。
    kind: Kind,
    /// 答える形式が源の形式と違うか。
    converts: bool,
    /// 源を読む割合。JPEG の絵だけは、答えの大きさに足りるまで縮めて読む。
    pub(super) shrink: Shrink,
    /// 計算。
    pub(super) scaler: Rc<Scaler>,
    /// 前に読んだ源の画素。
    pub(super) before: Before,
}

impl Scaling {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: [`Kind::scaler_holds`] の数の、源への参照 @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn holds(&self) -> Vec<u32> {
        vec![self.source; self.kind.scaler_holds(self.converts)]
    }
}

/// IWICBitmapScaler::Initialize。
///
/// # 契約
/// - 拒む: 大きさの変換でない物と、WIC の物でない源なら `End`。扱わない変換は `CmykConversion`・`FloatScaler`・`HugeScaler` で止まる
/// - 後: 源の NULL は E_INVALIDARG、初期化していない源はその源の答え (大きさの変換なら WINCODEC_ERR_COMPONENTNOTFOUND)、0 の大きさは E_INVALIDARG、初期化した後は WINCODEC_ERR_WRONGSTATE、大きすぎれば桁あふれ、パレットの無い索引の源は WINCODEC_ERR_PALETTEUNAVAILABLE、知らない補間は E_INVALIDARG の順に断る。他は源の参照を持って S_OK @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まり、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, width, height, mode): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    settled(initialized(ctx, this, under, Size { width, height }, mode))
}

/// [`initialize`] の中身。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの
/// - 後: 大きさの変換は初期化した @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 源のパレットを遅れて写す途中で止まり、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Size, u32) -> Result<(), Halt>)]
fn initialized(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, target: Size, mode: u32) -> Result<(), Halt> {
    const API: &str = "IWICBitmapScaler::Initialize";
    let Object::Scaler(state) = object(ctx, API, this)? else { return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()) };
    let ready = state.ready().is_ok();
    given(Va::new(under))?;
    let facts = source::looked_up(ctx, API, under)?;
    if target.width == 0 || target.height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    if ready {
        return Err(Refusal::WrongState.into());
    }
    rules::scaled(facts.format.bits(), target)?;
    let palette = source_palette(ctx, API, under, facts.format)?;
    let mode = interpolation(mode);
    let shrink = if frame::is_jpeg(ctx, under) { Shrink::closest(facts.size, target) } else { Shrink::Whole };
    let known = mode.unwrap_or(Interpolation::Nearest);
    let scaler = Scaler::new(known, facts.format, palette.as_ref(), shrink.size(facts.size), target).map_err(|refused| scaler_case(API, refused))?;
    if let Err(refused) = mode {
        *object_mut(ctx, API, this)? = Object::Scaler(State::Refused(scaler.format()));
        return Err(refused.into());
    }
    let kind = object(ctx, API, under)?.kind();
    let before = match known {
        Interpolation::Nearest | Interpolation::Linear | Interpolation::Fant => Before::Unused,
        Interpolation::Cubic | Interpolation::HighQualityCubic => Before::Nothing,
    };
    let scaling = Scaling { source: under, kind, converts: scaler.format() != facts.format, shrink, scaler: Rc::new(scaler), before };
    for held in scaling.holds() {
        retain(ctx, API, held)?;
    }
    *object_mut(ctx, API, this)? = Object::Scaler(State::Ready(scaling));
    Ok(())
}

/// 計算を作れない訳を、止まる訳にする。
///
/// # 契約
/// - 後: CMYK は `CmykConversion`、単精度の答えは `FloatScaler`、大きすぎる辺は `HugeScaler` で止まる `Halt` @kani(wic_scaler_refusals_stop)
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(&str, ScaleRefused) -> Halt)]
fn scaler_case(api: &'static str, refused: ScaleRefused) -> Halt {
    let case = match refused {
        ScaleRefused::Conversion(refused) => return super::converter::refusal(api, refused),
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
///
/// 篩型で絞らない: 語はどの値でも (拒む)
#[flux_rs::spec(fn(u32) -> Result<Interpolation, Refusal>)]
const fn interpolation(mode: u32) -> Result<Interpolation, Refusal> {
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
