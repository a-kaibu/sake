//! 切り抜き (IWICBitmapClipper) と向きの変換 (IWICBitmapFlipRotator)。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden) で測った。どれも一度だけ初期化でき、断った初期化は何も残さない。

use sake_image::{Rect, Turn};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::objects::{Halt, Object, add_ref, given, object, object_mut, query_interface, release, retain, settled};
use super::rules::{self, Kind, Refusal};
use super::source::{self, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::{Interface, Slot};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Clipper {
    /// 源 (参照を一つ持つ)。
    pub(super) source: u32,
    /// 源の中の矩形。
    pub(super) rect: Rect,
}

/// 初期化した向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Turner {
    /// 源。
    pub(super) source: u32,
    /// 源の種類。
    kind: Kind,
    /// 向き。
    pub(super) turn: Turn,
}

/// 向きの変換の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Turning {
    /// 初期化の前。
    New,
    /// 初期化していない源を断った後 (その源の参照を一つ持つ)。
    Refused(u32),
    /// 初期化した。
    Ready(Turner),
}

impl Turning {
    /// 初期化した中身。
    ///
    /// # 契約
    /// - 拒む: 初期化していなければ `NotInitialized`
    /// - 後: 初期化した中身を貸す @test(sake::guests wicconvert::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    #[flux_rs::spec(fn(&Self) -> Result<&Turner, Refusal>)]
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
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn holds(&self) -> Vec<u32> {
        match self {
            Turning::New => Vec::new(),
            Turning::Refused(source) => vec![*source],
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
    #[flux_rs::spec(fn(Self) -> Vec<u32>)]
    fn holds(self) -> Vec<u32> {
        vec![self.source; self.kind.turner_holds(self.turn.swaps())]
    }
}

/// IWICBitmapClipper::Initialize。
///
/// # 契約
/// - 拒む: 切り抜きでない物と、WIC の物でない源なら `End`。矩形を読めなければ access violation
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源か矩形の NULL・空の矩形・はみ出す矩形は E_INVALIDARG。他は源の参照を一つ持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @kani(wic_rectangles_are_checked)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, Va)) -> Result<Reply, End>)]
fn clipper_initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, rect): (u32, u32, Va)) -> Result<Reply, End> {
    settled(clipped(ctx, this, under, rect))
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
    match object(ctx, API, this)? {
        Object::Clipper(None) => {}
        Object::Clipper(Some(_)) => return Err(Refusal::WrongState.into()),
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Turner(_) | Object::Scaler(_) => {
            return Err(unsupported(API, WindowscodecsCase::NotWicObject).into());
        }
    }
    given(Va::new(under))?;
    given(rect)?;
    let size = source::outside(ctx, API, under)?.size;
    let rect = rules::clipped(source::words_at(ctx, rect, size)?, size)?;
    retain(ctx, API, under)?;
    *object_mut(ctx, API, this)? = Object::Clipper(Some(Clipper { source: under, rect }));
    Ok(())
}

/// IWICBitmapFlipRotator::Initialize。
///
/// # 契約
/// - 拒む: 向きの変換でない物と、WIC の物でない源なら `End`
/// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL は E_INVALIDARG、初期化していない源はその源の答え (切り抜きの他は、その源の参照を一つ持つ。もう一度初期化でき、そのとき古い参照は減らさない)。他は源の参照を持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むために借り、参照の数があふれれば止まる。断った初期化は何も残さない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, u32)) -> Result<Reply, End>)]
fn flip_initialize(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, options): (u32, u32, u32)) -> Result<Reply, End> {
    settled(turned(ctx, this, under, options))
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
    match object(ctx, API, this)? {
        Object::Turner(Turning::New | Turning::Refused(_)) => {}
        Object::Turner(Turning::Ready(_)) => return Err(Refusal::WrongState.into()),
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Scaler(_) => {
            return Err(unsupported(API, WindowscodecsCase::NotWicObject).into());
        }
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
