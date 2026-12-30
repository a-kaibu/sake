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
pub use sake_gdi32_core::LIGHT_SPAN;
pub use sake_gdi32_core::progress::{Numbered, Part};
use sake_gdi32_core::progress::{Margins, bar_width, inside, margins};

/// 塗りを明るくする絵の、左と右の縁の幅。間は一列。
const PULSE_SIDES: (i64, i64) = (21, 20);

/// 部品 `part` を矩形 `area` に描く並び (座標は描く面のもの)。
///
/// # 契約
/// - 拒む: [`bar_width`] の拒む矩形、幅が [`LIGHT_SPAN`] でない光は `None`
/// - 後: 枠は縁の四つの辺と中、塗りは 上下に 1 と左右に [`margins`] を空けた一色、光は左上からの絵、明るくする絵は左右の縁を残して幅を合わせた絵 @test(sake::guests japan::themebar::the_japanese_host_matches_windows) @test(sake::guests japan::wizprog::the_japanese_host_matches_windows) @test(sake::guests japan::wizrange::the_japanese_host_matches_windows) @test(sake::guests progcc6::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Part, Area) -> Option<Vec<Op>>)]
pub fn ops(part: Part, area: Area) -> Option<Vec<Op>> {
    let width = bar_width(area)?;
    match part {
        Part::Frame => {
            let mut ops: Vec<Op> = edges(area).map(|edge| Op::Opaque(edge, EDGE)).into();
            ops.push(Op::Opaque(inside(area, Margins { before: 1, after: 1 }), EMPTY));
            Some(ops)
        }
        Part::Fill => Some(vec![Op::Opaque(inside(area, margins(width)), FILLED)]),
        Part::Light => (width == i64::from(LIGHT_SPAN)).then(|| vec![Op::Picture(area, Picture { pixels: &LIGHT, width: LIGHT_WIDTH })]),
        Part::Pulse { share } => Some(vec![Op::Sliced(area, Sliced { picture: Picture { pixels: &PULSE, width: PULSE_WIDTH }, sides: PULSE_SIDES, share })]),
    }
}
