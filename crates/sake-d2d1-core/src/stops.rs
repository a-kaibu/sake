//! グラデーションの色の並び (ID2D1GradientStopCollection と 1.1) の作り方の判定と、読み書きする方法。
//!
//! 全て Windows 実機 (guest/d2dstops1.golden) で測った。1.1 の並びは、渡した色を「前」の色空間の値のまま混ぜて、
//! 混ぜた色を「後」の色空間へ直し、直した値のまま描く。

use sake_save::Save;
use sake_vector::color::{Route, Spaces, converted};
use sake_vector::ramp::Mix;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

use crate::cases::D2d1Case;

mod listed;
#[cfg(test)]
mod tests;

pub use listed::{Listed, get_extend_mode, get_gradient_stop_count, get_gradient_stops, get_gradient_stops1};

/// D2D1_COLOR_SPACE_SRGB。
const SRGB: u32 = 1;
/// D2D1_COLOR_SPACE_SCRGB。
const SCRGB: u32 = 2;
/// D2D1_BUFFER_PRECISION_8BPC_UNORM。
const BYTES: u32 = 1;
/// 最後の精度 (D2D1_BUFFER_PRECISION_32BPC_FLOAT)。
const LAST_PRECISION: u32 = 5;
/// 最後の外の塗り方 (D2D1_EXTEND_MODE_MIRROR)。
const LAST_EXTEND: u32 = 2;
/// D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED。
const PREMULTIPLIED: u32 = 1;

/// 描画先の CreateGradientStopCollection の最後の混ぜ方 (D2D1_GAMMA_1_0)。光の強さで混ぜる。
pub const LINEAR_GAMMA: u32 = 1;

/// 描画先の CreateGradientStopCollection に渡す値。
#[derive(Clone, Copy, Debug)]
pub struct LegacyAsked {
    /// 色の数。
    pub count: u32,
    /// 混ぜ方 (D2D1_GAMMA)。
    pub gamma: u32,
    /// 外の塗り方 (D2D1_EXTEND_MODE)。
    pub extend: u32,
}

/// 描画先の色の並びを作れるか。
///
/// # 契約
/// - 後: 色が一つはあり、混ぜ方が 0 か 1、外の塗り方が 0 から 2 なら `true` @kani(d2d_stop_collections) @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[must_use]
pub const fn legacy_acceptable(asked: LegacyAsked) -> bool {
    let LegacyAsked { count, gamma, extend } = asked;
    count != 0 && gamma <= LINEAR_GAMMA && extend <= LAST_EXTEND
}

/// 色の並びの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Made {
    /// 描画先の CreateGradientStopCollection。
    Legacy {
        /// D2D1_GAMMA_1_0 (光の強さで混ぜる)。
        linear: bool,
    },
    /// 装置の文脈の CreateGradientStopCollection。
    Context(Described),
}

/// 装置の文脈の方法に渡す色の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Described {
    /// 渡した色の空間 (D2D1_COLOR_SPACE)。
    pub pre: u32,
    /// 混ぜる色の空間。
    pub post: u32,
    /// 表の精度 (D2D1_BUFFER_PRECISION)。
    pub precision: u32,
    /// 透けを掛けてから混ぜるか。
    pub premultiplied: bool,
}

/// 装置の文脈の方法の引数の番号。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 色の数。
    pub count: u32,
    /// 渡す色の空間。
    pub pre: u32,
    /// 混ぜる色の空間。
    pub post: u32,
    /// 表の精度。
    pub precision: u32,
    /// 外の塗り方。
    pub extend: u32,
    /// 透けの混ぜ方。
    pub mode: u32,
}

/// 作れない引数の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// E_INVALIDARG。
    Argument,
    /// D2D1_BUFFER_PRECISION_UNKNOWN の D2DERR_UNSUPPORTED_OPERATION。
    Precision,
}

/// 引数 `asked` の色の扱い。
///
/// # 契約
/// - 後: 色が無いか、知らない色空間、外の塗り方、混ぜ方、精度は `Argument`。他が正しくて精度が 0 なら `Precision` @test(sake_d2d1_core::stops::tests::only_known_numbers_describe_a_collection) @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn described(asked: Asked) -> Result<Described, Rejected> {
    let Asked { count, pre, post, precision, extend, mode } = asked;
    let space = |space: u32| space == SRGB || space == SCRGB;
    if count == 0 || !space(pre) || !space(post) || precision > LAST_PRECISION || extend > LAST_EXTEND || mode > PREMULTIPLIED {
        return Err(Rejected::Argument);
    }
    if precision == 0 {
        return Err(Rejected::Precision);
    }
    Ok(Described { pre, post, precision, premultiplied: mode == PREMULTIPLIED })
}

impl Made {
    /// GetColorInterpolationGamma の答え (D2D1_GAMMA)。
    ///
    /// # 契約
    /// - 後: 渡す色が光の強さなら 1、他は 0 @test(sake_d2d1_core::stops::tests::legacy_collections_read_as_described)
    #[must_use]
    pub fn gamma(self) -> u32 {
        u32::from(self.description().pre == SCRGB)
    }

    /// 1.1 の方法が答える色の扱い。
    ///
    /// # 契約
    /// - 後: 描画先の方法の並びは、混ぜ方が光の強さなら前が scRGB、後は sRGB、8 ビット、透けを掛けずに混ぜる @test(sake_d2d1_core::stops::tests::legacy_collections_read_as_described) @test(sake::guests d2dstops1::the_default_host_matches_windows)
    #[must_use]
    pub const fn description(self) -> Described {
        match self {
            Made::Legacy { linear } => Described { pre: if linear { SCRGB } else { SRGB }, post: SRGB, precision: BYTES, premultiplied: false },
            Made::Context(held) => held,
        }
    }

    /// GetGradientStops1 が答える色。`color` は渡した赤、緑、青、透け。
    ///
    /// # 契約
    /// - 後: 描画先の方法の光の強さの並びは線形の値に直す。他は渡したまま @test(sake::guests d2dstops1::the_default_host_matches_windows)
    #[must_use]
    pub fn shown(self, color: [Real; 4]) -> [Real; 4] {
        match self {
            Made::Legacy { linear: true } => converted(Route::Decode, color),
            Made::Legacy { linear: false } | Made::Context(_) => color,
        }
    }

    /// 描くときの扱い。
    ///
    /// # 契約
    /// - 後: 描画先の方法の並びは混ぜ方で混ぜる。装置の文脈の 8 ビットの並びは前の空間の色を混ぜてから後の空間へ直す。他の精度は `None` (測っていない) @test(sake_d2d1_core::stops::tests::only_byte_tables_are_drawn) @test(sake::guests d2dstops1::the_default_host_matches_windows)
    #[must_use]
    pub const fn drawing(self) -> Option<Mix> {
        match self {
            Made::Legacy { linear } => Some(if linear { Mix::Linear } else { Mix::Encoded(Route::Same) }),
            Made::Context(held) => {
                let Some(route) = Route::between(Spaces { from: held.pre, to: held.post }) else { return None };
                if held.precision != BYTES {
                    return None;
                }
                Some(if held.premultiplied { Mix::Premultiplied(route) } else { Mix::Encoded(route) })
            }
        }
    }
}

/// 色の並びの物を番地で引く。
pub trait StopCollections {
    /// 番地 `at` の並びの作り方。並びでなければ `None`。
    fn made(&self, at: u32) -> Option<Made>;
    /// 番地 `at` の並びの色 (位置と赤、緑、青、透けの語) と、外の塗り方。
    fn listed(&self, at: u32) -> Option<(&[[u32; 5]], u32)>;
}

/// 値を読む方法の借りる状態。
pub struct State<'a> {
    /// 色の並びの物。
    pub collections: &'a dyn StopCollections,
}

/// 引数の並びの作り方。
///
/// # 契約
/// - 拒む: 色の並びでなければ `NotObject` で止まる
/// - 後: その物の作り方 @test(sake_d2d1_core::stops::tests::other_objects_stop)
fn made(state: &State<'_>, this: ComObject) -> Result<Made, Halt> {
    state.collections.made(this.0).ok_or(Halt::Refused(D2d1Case::NotObject.into()))
}

/// ID2D1GradientStopCollection::GetColorInterpolationGamma。
///
/// # 契約
/// - 拒む: [`made`] の拒むもの
/// - 後: [`Made::gamma`] @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_color_interpolation_gamma(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(made(&state, this)?.gamma()))
}

/// ID2D1GradientStopCollection1::GetPreInterpolationSpace。
///
/// # 契約
/// - 拒む: [`made`] の拒むもの
/// - 後: 渡す色の空間 @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn get_pre_interpolation_space(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(made(&state, this)?.description().pre))
}

/// ID2D1GradientStopCollection1::GetPostInterpolationSpace。
///
/// # 契約
/// - 拒む: [`made`] の拒むもの
/// - 後: 混ぜる色の空間 @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn get_post_interpolation_space(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(made(&state, this)?.description().post))
}

/// ID2D1GradientStopCollection1::GetBufferPrecision。
///
/// # 契約
/// - 拒む: [`made`] の拒むもの
/// - 後: 表の精度 @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn get_buffer_precision(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(made(&state, this)?.description().precision))
}

/// ID2D1GradientStopCollection1::GetColorInterpolationMode。
///
/// # 契約
/// - 拒む: [`made`] の拒むもの
/// - 後: 透けを掛けてから混ぜるなら 1、他は 0 @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn get_color_interpolation_mode(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(made(&state, this)?.description().premultiplied)))
}
