//! 視覚スタイルの進み具合の棒 ("Progress") の部品の絵。uxtheme の DrawThemeBackground と、comctl32 の版 6 の msctls_progress32 が描く。
//!
//! 日本語版 Windows 実機 (808、guest/themebar.ja-golden、高さ 19)。どれも画素の上の 8 ビットも書く:
//! - 部品 1 (枠) は幅 1 の BCBCBC の縁と、E6E6E6 の中。
//! - 部品 5 (塗り) は 0F7B0F。上下の縁の画素は塗らず、左右の縁は幅が狭ければ塗る ([`margins`])。
//! - 部品 8 (光) は 127 × 19 の、地に重ねる絵。
//! - 部品 7 は、光が流れる間、塗りの全体に重ねて明るくする、左に 21・右に 20 の縁のある白い絵 (guest/wizrange.ja-golden)。

use crate::look::{Op, Picture, Sliced, edges};
use crate::surface::{Area, Rgb};

include!(concat!(env!("OUT_DIR"), "/theme_light_table.rs"));
include!(concat!(env!("OUT_DIR"), "/theme_pulse_table.rs"));

/// 枠の色。
const EDGE: Rgb = Rgb { red: 0xBC, green: 0xBC, blue: 0xBC };
/// 進んでいないところの色。
const EMPTY: Rgb = Rgb { red: 0xE6, green: 0xE6, blue: 0xE6 };
/// 塗りの色。
const FILLED: Rgb = Rgb { red: 0x0F, green: 0x7B, blue: 0x0F };
/// 描く高さ。10 から 24 の全てと 25・26・28・32・40・48 を測った (guest/progcc6.golden)。光と明るくする絵は高さ 18 の絵を伸び縮みさせる。
const HEIGHTS: core::ops::RangeInclusive<i64> = 10..=48;
pub use sake_gdi32_core::LIGHT_SPAN;

/// 塗りを明るくする絵の、左と右の縁の幅。間は一列。
const PULSE_SIDES: (i64, i64) = (21, 20);

/// 部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 枠と地。
    Frame,
    /// 塗り。
    Fill,
    /// 塗りの上を流れる光。
    Light,
    /// 光が流れる間、塗りの全体を明るくする絵。`share` / 255 に薄める。
    Pulse {
        /// 絵の全体に掛ける不透明度。
        share: u8,
    },
}

impl Part {
    /// 部品 `part` の状態 `state`。
    ///
    /// # 契約
    /// - 拒む: 測っていない部品と状態は `None`
    /// - 後: 状態 1 の部品 1 は枠、5 は塗り、7 は薄めない明るくする絵、8 は光 @kani(gdi_progress_parts) @test(sake::wizard themebar_matches_japanese_windows)
    #[must_use]
    #[flux_rs::spec(fn(u32, u32) -> Option<Part>)]
    pub const fn numbered(part: u32, state: u32) -> Option<Part> {
        match (part, state) {
            (1, 1) => Some(Part::Frame),
            (5, 1) => Some(Part::Fill),
            (7, 1) => Some(Part::Pulse { share: u8::MAX }),
            (8, 1) => Some(Part::Light),
            _ => None,
        }
    }
}

/// 幅 `width` の塗りの、左と右に空ける幅。
///
/// # 契約
/// - 後: 幅 24 までは空けず、25 は右に、26 からは左右に 1 ずつ空ける @kani(gdi_progress_margins) @test(sake::wizard themebar_matches_japanese_windows)
#[must_use]
#[flux_rs::spec(fn(i64) -> (i64, i64))]
const fn margins(width: i64) -> (i64, i64) {
    match width {
        i64::MIN..=24 => (0, 0),
        25 => (0, 1),
        26..=i64::MAX => (1, 1),
    }
}

/// 部品 `part` を矩形 `area` に描く並び (座標は描く面のもの)。
///
/// # 契約
/// - 拒む: 高さが [`HEIGHTS`] でない矩形、幅の無い矩形、幅が [`LIGHT_SPAN`] でない光は `None`
/// - 後: 枠は縁の四つの辺と中、塗りは 上下に 1 と左右に [`margins`] を空けた一色、光は左上からの絵、明るくする絵は左右の縁を残して幅を合わせた絵 @test(sake::wizard themebar_matches_japanese_windows) @test(sake::wizard wizprog_matches_japanese_windows) @test(sake::wizard wizrange_matches_japanese_windows) @test(sake::guests progcc6::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Part, Area) -> Option<Vec<Op>>)]
pub fn ops(part: Part, area: Area) -> Option<Vec<Op>> {
    let Area { left, top, right, bottom } = area;
    let width = right.checked_sub(left).filter(|width| *width > 0)?;
    if !HEIGHTS.contains(&bottom.checked_sub(top)?) {
        return None;
    }
    let inner = |(before, after): (i64, i64)| Area { left: left.saturating_add(before), top: top.saturating_add(1), right: right.saturating_sub(after), bottom: bottom.saturating_sub(1) };
    match part {
        Part::Frame => {
            let mut ops: Vec<Op> = edges(area).map(|edge| Op::Opaque(edge, EDGE)).into();
            ops.push(Op::Opaque(inner((1, 1)), EMPTY));
            Some(ops)
        }
        Part::Fill => Some(vec![Op::Opaque(inner(margins(width)), FILLED)]),
        Part::Light => (width == i64::from(LIGHT_SPAN)).then(|| vec![Op::Picture(area, Picture { pixels: &LIGHT, width: LIGHT_WIDTH })]),
        Part::Pulse { share } => Some(vec![Op::Sliced(area, Sliced { picture: Picture { pixels: &PULSE, width: PULSE_WIDTH }, sides: PULSE_SIDES, share })]),
    }
}

#[cfg(kani)]
mod proofs;
