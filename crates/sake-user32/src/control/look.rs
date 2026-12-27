//! コントロールの絵: 種類・大きさ・状態・文字の寸法から、描くものの並びを [`sake_user32_core::look`] で決め、gdi32 の
//! [`sake_gdi32::look`] へ渡して描く。
//!
//! Windows 実機 (guest/dxmenu.golden・guest/ctlpaint.golden の pixels、視覚の様式の無いコントロール) の形:
//! - 押しボタン: 外の縁は上と左が COLOR_3DHILIGHT・下と右が COLOR_3DDKSHADOW、内の縁は COLOR_3DLIGHT と COLOR_3DSHADOW。押している間は
//!   上と左が COLOR_3DDKSHADOW と COLOR_3DSHADOW、下と右が COLOR_3DHILIGHT と COLOR_3DLIGHT (guest/ctlpaint.golden)。既定の
//!   押しボタンはその外に COLOR_WINDOWFRAME の枠があり、縁は 1 だけ内になり、押している間の縁は COLOR_3DSHADOW の一重。
//!   フォーカスの点線は縁から 3 だけ内。文字は、下線の 1 行を足した高さの真ん中で、押している間は右と下へ 1 ずれ、使えないとチェック ボックスと同じ (guest/sfxpress.golden)。
//! - チェック ボックス: 左の、高さの真ん中に 13 × 13 の沈んだ箱。文字は左から [`check_text`]、フォーカスの点線は文字を
//!   左と上に 1、右に 1、下に 2 だけ囲み、コントロールの中に収める。無効なら箱の内は COLOR_3DFACE、印は COLOR_3DSHADOW、文字は右下に 1 ずれた COLOR_3DHILIGHT の上の COLOR_3DSHADOW。
//!   使えないボタンの文字は、フォントの品質によらず白黒の画素。フォーカスの点線は、COLOR_3DFACE との排他的論理和。
//! - 組の枠: 文字の高さの半分から下の、刻んだ線の矩形。文字は左から 9 で、その左右 2 までは線を消す。
//! - コンボボックス: 沈んだ縁 (2) の内をブラシで塗り、右に 17 の幅の浮いたボタンと下向きの三角 ([`arrow_of`])。
//! - Edit: 文字の左に、フォントの余白 (gdi32 の `edit_margin`)。
//!
//! Windows 実機 (guest/dlgstart.golden の pixels) の形:
//! - 選んだ文字は、文字の幅より 1 だけ広い COLOR_HIGHLIGHT の上の COLOR_HIGHLIGHTTEXT。キャレットは選択の終わりの、幅 1・行の高さの反転。
//! - 刻んだ線の Static は [`static_edge`] だけ。像の Static は像をそのまま写す。
//! - 進み具合の棒 (PBS_SMOOTH) は [`static_edge`] の中に [`progress_ops`]。

use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing, TextSize};
use sake_gdi32::surface::{Area, Rgb};
use sake_geom::{Point, Size};
use sake_user32_core::look::{self as drawing, Along, Draw, Ink, Reach, Slack};

pub use sake_user32_core::look::{Align, Label, Mnemonic, Shown, arrow_of, check_text, mnemonic, nested};
pub(crate) use sake_user32_core::look::{BOX, FOCUS_INSET, GROUP_TEXT};

use crate::syscolor::rgb;

/// 描くコントロールの種類と状態。
pub type Look = drawing::Look<Hgdi>;
/// 描くときの色。
pub type Paints = drawing::Paints<Hgdi>;

/// 色 `ink` の値。
///
/// # 契約
/// - 後: システムの色は GetSysColor の値、与えられた色はそのまま @test(sake::guests dxmenu::the_default_host_matches_windows)
fn colored(ink: Ink) -> Rgb {
    match ink {
        Ink::System(color) => rgb(color),
        Ink::Given(given) => given,
    }
}

/// gdi32 の描くもの。
///
/// # 契約
/// - 後: 形はそのままで、色を [`colored`] で値にしたもの @test(sake::guests dxmenu::the_default_host_matches_windows)
fn op(draw: Draw<Hgdi>) -> Op {
    match draw {
        Draw::Fill(area, ink) => Op::Fill(area, colored(ink)),
        Draw::Brush(area, brush) => Op::Brush(area, brush),
        Draw::Dots(area, ink) => Op::Dots(area, colored(ink)),
        Draw::Bitmap(at, bitmap) => Op::Bitmap((at.x, at.y), bitmap),
        Draw::Text(at, text, ink, smoothing) => Op::Text((at.x, at.y), text, colored(ink), smoothing),
    }
}

/// gdi32 の描くものの並び。
///
/// # 契約
/// - 後: 順のまま [`op`] にしたもの @test(sake::guests dxmenu::the_default_host_matches_windows)
fn all(draws: Vec<Draw<Hgdi>>) -> Vec<Op> {
    draws.into_iter().map(op).collect()
}

/// 矩形 `whole` の沈んだ二重の縁。
///
/// # 契約
/// - 後: `ops` の後ろに二つの縁を足し、縁の内の矩形を返す @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ops
pub(crate) fn sunken(ops: &mut Vec<Op>, whole: Area) -> Area {
    let mut draws = Vec::new();
    let inside = drawing::sunken(&mut draws, whole);
    ops.extend(all(draws));
    inside
}

/// 文字 `label` を左上 `at` に色 `color` で描く。
///
/// # 契約
/// - 後: `ops` の後ろに文字と、下線があればその塗りを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Vec<Op>, &Label, (i64, i64), Rgb, Smoothing))]
pub(crate) fn write(ops: &mut Vec<Op>, label: &Label, (x, y): (i64, i64), color: Rgb, smoothing: Smoothing) {
    let mut draws = Vec::new();
    drawing::write(&mut draws, label, Point { x, y }, Ink::Given(color), smoothing);
    ops.extend(all(draws));
}

/// 折り返した固定文の絵。
///
/// # 契約
/// - 後: [`drawing::paragraph`] の並び @test(sake::guests ctlwrap::the_default_host_matches_windows)
pub(crate) fn paragraph(align: Align, whole: Area, rows: &[(i64, Label)], paints: Paints) -> Vec<Op> {
    all(drawing::paragraph(align, whole, rows, paints))
}

/// 大きさ `size` の箱を、幅か高さ `room` の真ん中に置いた端。
///
/// # 契約
/// - 後: [`drawing::middle`] の答え @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (写すだけ)
#[must_use]
pub const fn middle(room: i64, size: i64) -> i64 {
    drawing::middle(Slack { room, size })
}

/// 左の余白 `left` の Edit の、全体の寸法が `size` の文字の、始めから幅 `before` の所のキャレット。
///
/// # 契約
/// - 後: [`drawing::caret_area`] の矩形 @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (写すだけ)
#[must_use]
pub const fn caret_area(size: TextSize, left: i64, before: i64) -> Area {
    drawing::caret_area(size, Along { left, before })
}

/// WS_EX_STATICEDGE の縁 (矩形 `area` はウィンドウの全体)。
///
/// # 契約
/// - 後: [`drawing::static_edge`] の並び @test(sake::guests dlgstart::the_default_host_matches_windows)
#[must_use]
pub fn static_edge(area: Area) -> Vec<Op> {
    all(drawing::static_edge(area))
}

/// 作った様式の RICHEDIT の縁 (矩形 `area` はウィンドウの全体)。
///
/// # 契約
/// - 後: [`drawing::rich_frame`] の並び @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub fn rich_frame(area: Area) -> Vec<Op> {
    all(drawing::rich_frame(area))
}

/// 進み具合の棒の長さ。
///
/// # 契約
/// - 後: [`drawing::progress_length`] の長さ @test(sake::guests sfxpress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (写すだけ)
#[must_use]
pub fn progress_length(room: u32, low: i32, high: i32, pos: i32) -> i64 {
    drawing::progress_length(room, Reach { low, high, pos })
}

/// クライアントの大きさ `(width, height)` の、滑らかな進み具合の棒の絵。
///
/// # 契約
/// - 後: [`drawing::progress_ops`] の並び @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (写すだけ)
#[must_use]
pub fn progress_ops((width, height): (u32, u32), length: i64) -> Vec<Op> {
    all(drawing::progress_ops(Size { width, height }, length))
}

/// 大きさ `(width, height)` のコントロールの絵の並び。
///
/// # 契約
/// - 後: [`drawing::ops`] の並び @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (写すだけ)
#[must_use]
pub fn ops(look: Look, (width, height): (u32, u32), label: &Label, paints: Paints) -> Vec<Op> {
    all(drawing::ops(look, Size { width, height }, label, paints))
}
