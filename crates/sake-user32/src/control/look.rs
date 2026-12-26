//! コントロールの絵: 種類・大きさ・状態・文字の寸法から、描くもの ([`Op`]) の並びを決める。描くのは gdi32 の
//! [`sake_gdi32::look`]。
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
//! - Edit: 文字の左に、フォントの余白 ([`sake_gdi32::Gdi::edit_margin`])。
//!
//! Windows 実機 (guest/dlgstart.golden の pixels) の形:
//! - 選んだ文字は、文字の幅より 1 だけ広い COLOR_HIGHLIGHT の上の COLOR_HIGHLIGHTTEXT。キャレットは選択の終わりの、幅 1・行の高さの反転。
//! - 刻んだ線の Static は [`static_edge`] だけ。像の Static は像をそのまま写す。
//! - 進み具合の棒 (PBS_SMOOTH) は [`static_edge`] の中に [`progress_ops`]。

use core::num::TryFromIntError;
use core::num::NonZeroU64;

use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing, TextSize, edges};
use sake_gdi32::surface::{Area, Rgb};
use crate::syscolor::{Color, rgb};

use super::SM_CXVSCROLL;

/// Static の文字の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// 左 (SS_LEFT)。
    Left,
    /// 真ん中 (SS_CENTER)。
    Center,
    /// 右 (SS_RIGHT)。
    Right,
}

/// ボタンの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 印があるか (押しボタンは `None`)。
    pub checked: Option<bool>,
    /// 押されて見えるか。
    pub pressed: bool,
    /// フォーカスがあるか。
    pub focused: bool,
}

/// 描くコントロールの種類と状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// 押しボタン。
    Push {
        /// 既定の押しボタンか。
        default: bool,
        /// 押された見かけ・フォーカス。
        shown: Shown,
        /// 使えるか。
        enabled: bool,
    },
    /// チェック ボックス。
    Check {
        /// 印・押された見かけ・フォーカス。
        shown: Shown,
        /// 使えるか。
        enabled: bool,
        /// 文字の左端 ([`check_text`])。
        left: i64,
    },
    /// 組の枠。
    Group,
    /// 全面を一色で塗る矩形の固定文 (SS_BLACKRECT・SS_GRAYRECT・SS_WHITERECT)。
    Filled(Color),
    /// 外の 1 画素だけを一色で塗る枠の固定文 (SS_BLACKFRAME・SS_GRAYFRAME・SS_WHITEFRAME)。
    Outlined(Color),
    /// 一行の文字の Static。
    Text(Align),
    /// コンボボックスの縁とボタン。
    Combo {
        /// 使えるか。
        enabled: bool,
        /// 三角 ([`arrow_of`])。
        arrow: Arrow,
    },
    /// Edit の背景。
    EditBack,
    /// Edit の文字。
    EditText {
        /// 使えるか。
        enabled: bool,
        /// 左の余白。
        left: i64,
    },
    /// Edit の選んだ文字 (絵の文字は選んだ分だけ)。
    EditChosen {
        /// 選んだ文字の左端。
        left: i64,
    },
    /// 刻んだ線の Static のクライアント (縁は [`static_edge`])。
    Etched,
    /// 像の Static。
    Image(Hgdi),
}

/// コントロールの文字と、その寸法。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// 文字 (接頭の & を除いた後)。
    pub text: Vec<u8>,
    /// 寸法。
    pub size: TextSize,
    /// 下線を引く文字の、左端からの位置と幅。
    pub underline: Option<(i64, i64)>,
}

/// 描くときの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paints {
    /// WM_CTLCOLOR* の答えのブラシ。
    pub brush: Hgdi,
    /// DC の文字の色。
    pub text: Rgb,
}

/// 箱の辺。
pub(super) const BOX: i64 = 13;
/// チェック ボックスの箱と文字の間の、「0」の幅の半分のほかの幅。
const CHECK_GAP: i64 = 2;
/// 押しボタンの縁からフォーカスの点線まで。
pub(crate) const FOCUS_INSET: i64 = 3;
/// 組の枠の文字の左端。
pub(super) const GROUP_TEXT: i64 = 9;
/// 組の枠の文字の左右の、線を消す幅。
const GROUP_GAP: i64 = 2;
/// 下線の太さ。文字を高さの真ん中に置くときは、下線の分も入れる。
const UNDERLINE: i64 = 1;
/// 印の、箱の左上からの (列の始め, 列の終わり, 行)。
const MARK: [(i64, i64, i64); 9] = [(9, 10, 3), (8, 10, 4), (3, 4, 5), (7, 10, 5), (3, 5, 6), (6, 9, 6), (3, 8, 7), (4, 7, 8), (5, 6, 9)];

/// 開くボタンの下向きの三角。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrow {
    /// ボタンの左上からの位置。
    pub(super) at: (i64, i64),
    /// 行の数。一番上の行の幅は行の数の 2 倍より 1 狭く、一行ごとに左右が 1 縮む。
    pub(super) rows: i64,
}

/// 高さ `height` のコンボボックスの三角。
///
/// 三角はボタンの幅 (17) と高さ (`height` より 4 低い) の小さい方の大きさの字で、ボタンの高さが 17 になる 21 からは同じ形を上下の真ん中に置く。
/// Windows 実機 (guest/comboface.golden) では 21 から 41 までの 11 個の高さの全てがそうなる。
///
/// # 契約
/// - 拒む: 21 より低く、測った 16・17・19・20 でもなければ `None`
/// - 後: 16・17・19 は幅 5 の 3 行、20 からは幅 7 の 4 行。21 からは位置が左から 5、上から 7 と、21 を超えた分の半分 (切り捨て) の和 @test(sake::guests comboface::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows) @kani(user_combo_arrow)
///
/// 篩型で絞らない: 高さはどの値でも (表を引いて足すだけ)
#[must_use]
pub fn arrow_of(height: u32) -> Option<Arrow> {
    match height {
        16 => Some(Arrow { at: (5, 4), rows: 3 }),
        17 => Some(Arrow { at: (6, 5), rows: 3 }),
        19 => Some(Arrow { at: (6, 7), rows: 3 }),
        20 => Some(Arrow { at: (4, 6), rows: 4 }),
        21.. => Some(Arrow { at: (5, i64::from(height.saturating_sub(21) / 2).saturating_add(7)), rows: 4 }),
        0..=15 | 18 => None,
    }
}

/// 「0」の幅が `digit` のフォントの、チェック ボックスの文字の左端。
///
/// # 契約
/// - 後: 箱の幅 13 と 2 と、`digit` の半分 (切り捨て) の和。guest/dxmenu.golden は 4 で 17、guest/dxmenuja.golden と guest/ctlpaint.golden は 6 で 18、guest/ctlpaint.golden は 8 で 19 @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (飽和する)
#[must_use]
pub const fn check_text(digit: i64) -> i64 {
    BOX.saturating_add(CHECK_GAP).saturating_add(digit.wrapping_div(2))
}

/// 矩形 `area` を各辺から `by` だけ縮めたもの。
///
/// # 契約
/// - 後: 四辺を内へ `by` 動かした矩形 @kani(user_look_nested)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
pub const fn nested(area: Area, by: i64) -> Area {
    Area { left: area.left.saturating_add(by), top: area.top.saturating_add(by), right: area.right.saturating_sub(by), bottom: area.bottom.saturating_sub(by) }
}

/// 矩形 `area` の幅 1 の縁: 上と左は `lit`、下と右は `dark` (右上と左下の角は `dark`)。
///
/// # 契約
/// - 後: `ops` の後ろに四つの塗りを足した @test(the_edge_gives_the_corners_to_the_lower_right)
/// - 変える: ops
fn edge(ops: &mut Vec<Op>, area: Area, lit: Color, dark: Color) {
    let Area { left, top, right, bottom } = area;
    let (inner_right, inner_bottom) = (right.saturating_sub(1), bottom.saturating_sub(1));
    ops.push(Op::Fill(Area { left, top, right: inner_right, bottom: top.saturating_add(1) }, rgb(lit)));
    ops.push(Op::Fill(Area { left, top, right: left.saturating_add(1), bottom: inner_bottom }, rgb(lit)));
    ops.push(Op::Fill(Area { left: inner_right, top, right, bottom }, rgb(dark)));
    ops.push(Op::Fill(Area { left, top: inner_bottom, right, bottom }, rgb(dark)));
}

/// 矩形 `whole` の沈んだ二重の縁。
///
/// # 契約
/// - 後: `ops` の後ろに二つの縁を足し、縁の内の矩形を返す @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ops
pub(crate) fn sunken(ops: &mut Vec<Op>, whole: Area) -> Area {
    edge(ops, whole, Color::Shadow3d, Color::Hilight3d);
    edge(ops, nested(whole, 1), Color::DarkShadow3d, Color::Light3d);
    nested(whole, 2)
}

/// 文字 `label` を左上 `at` に色 `color` で描く (下線は基線の下を 1 行空けた 1 行)。
///
/// # 契約
/// - 後: `ops` の後ろに文字と、下線があればその塗りを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Vec<Op>, &Label, (i64, i64), Rgb, Smoothing))]
pub(crate) fn write(ops: &mut Vec<Op>, label: &Label, at: (i64, i64), color: Rgb, smoothing: Smoothing) {
    if label.text.is_empty() {
        return;
    }
    ops.push(Op::Text(at, label.text.clone(), color, smoothing));
    if let Some((from, width)) = label.underline {
        let left = at.0.saturating_add(from);
        let top = at.1.saturating_add(label.size.ascent).saturating_add(UNDERLINE);
        ops.push(Op::Fill(Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(1) }, color));
    }
}

/// 寄せ `align` の一行の文字 `label` の、コントロール `whole` の中の左端。
///
/// # 契約
/// - 後: 左寄せは 0、右寄せは余った幅、中央はその半分 (0 の側へ丸める) @test(sake::guests ctlwrap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (飽和する)
const fn aligned(align: Align, whole: Area, label: &Label) -> i64 {
    let spare = whole.right.saturating_sub(label.size.width);
    match align {
        Align::Left => 0,
        Align::Center => spare.wrapping_div(2),
        Align::Right => spare,
    }
}

/// 折り返した固定文の絵: コントロールを塗り、行 `rows` (上端と文字) を上から寄せ `align` で書く。
///
/// # 契約
/// - 後: 塗りの後に行の順の文字。下の端より下の行は書かない (はみ出す行は切り取られる) @test(sake::guests ctlwrap::the_default_host_matches_windows)
pub(crate) fn paragraph(align: Align, whole: Area, rows: &[(i64, Label)], paints: Paints) -> Vec<Op> {
    let mut ops = vec![Op::Brush(whole, paints.brush)];
    for (top, label) in rows.iter().filter(|(top, _)| *top < whole.bottom) {
        write(&mut ops, label, (aligned(align, whole, label), *top), paints.text, Smoothing::Font);
    }
    ops
}

/// 使えないコントロールの文字: 右下に 1 ずれた明るい文字の上に暗い文字。
///
/// # 契約
/// - 後: `ops` の後ろに二度の文字を足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Vec<Op>, &Label, (i64, i64)))]
fn write_disabled(ops: &mut Vec<Op>, label: &Label, at: (i64, i64)) {
    write(ops, label, (at.0.saturating_add(1), at.1.saturating_add(1)), rgb(Color::Hilight3d), Smoothing::Never);
    write(ops, label, at, rgb(Color::Shadow3d), Smoothing::Never);
}

/// 大きさ `size` の箱を、幅か高さ `room` の真ん中に置いた端 (割り算は切り捨て)。
///
/// # 契約
/// - 後: (`room` - `size`) / 2 (0 へ向けて切り捨て) @kani(user_control_face)
///
/// 篩型で絞らない: 長さはどの値でも (飽和する)
#[must_use]
pub const fn middle(room: i64, size: i64) -> i64 {
    room.saturating_sub(size).wrapping_div(2)
}

/// 押しボタン。
///
/// # 契約
/// - 後: `ops` の後ろに、枠・縁・面・文字・点線の並びを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Vec<Op>, Area, &Label, Paints, bool, Shown, bool))]
fn push_button(ops: &mut Vec<Op>, whole: Area, label: &Label, paints: Paints, default: bool, Shown { pressed, focused, .. }: Shown, enabled: bool) {
    let body = if default {
        for part in edges(whole) {
            ops.push(Op::Fill(part, rgb(Color::WindowFrame)));
        }
        nested(whole, 1)
    } else {
        whole
    };
    ops.push(Op::Brush(body, paints.brush));
    if pressed && default {
        for part in edges(body) {
            ops.push(Op::Fill(part, rgb(Color::Shadow3d)));
        }
    } else if pressed {
        edge(ops, body, Color::DarkShadow3d, Color::Hilight3d);
        edge(ops, nested(body, 1), Color::Shadow3d, Color::Light3d);
    } else {
        edge(ops, body, Color::Hilight3d, Color::DarkShadow3d);
        edge(ops, nested(body, 1), Color::Light3d, Color::Shadow3d);
    }
    let shift = i64::from(pressed);
    let at = (middle(whole.right, label.size.width).saturating_add(shift), middle(whole.bottom, label.size.height.saturating_add(UNDERLINE)).saturating_add(shift));
    if enabled {
        write(ops, label, at, rgb(Color::ButtonText), Smoothing::Font);
    } else {
        write_disabled(ops, label, at);
    }
    if focused {
        ops.push(Op::Dots(nested(body, FOCUS_INSET), rgb(Color::Face3d)));
    }
}

/// チェック ボックス。
///
/// # 契約
/// - 後: `ops` の後ろに、背景・箱・印・文字・点線の並びを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Vec<Op>, Area, &Label, Paints, Shown, bool, i64))]
fn check_box(ops: &mut Vec<Op>, whole: Area, label: &Label, paints: Paints, shown: Shown, enabled: bool, left: i64) {
    let Shown { checked, pressed, focused } = shown;
    ops.push(Op::Brush(whole, paints.brush));
    let top = middle(whole.bottom, BOX);
    let frame = Area { left: 0, top, right: BOX, bottom: top.saturating_add(BOX) };
    let inside = if enabled && !pressed { Color::Window } else { Color::Face3d };
    ops.push(Op::Fill(frame, rgb(inside)));
    sunken(ops, frame);
    if checked == Some(true) {
        let ink = if enabled { Color::WindowText } else { Color::Shadow3d };
        for (from, to, row) in MARK {
            let top = top.saturating_add(row);
            ops.push(Op::Fill(Area { left: from, top, right: to, bottom: top.saturating_add(1) }, rgb(ink)));
        }
    }
    let at = (left, middle(whole.bottom, label.size.height.saturating_add(UNDERLINE)));
    if enabled {
        write(ops, label, at, paints.text, Smoothing::Font);
    } else {
        write_disabled(ops, label, at);
    }
    if focused {
        let around = Area { left: left.saturating_sub(1), top: at.1.saturating_sub(1), right: left.saturating_add(label.size.width).saturating_add(1), bottom: at.1.saturating_add(label.size.height).saturating_add(2) };
        ops.push(Op::Dots(around.intersect(whole), rgb(Color::Face3d)));
    }
}

/// 組の枠。
///
/// # 契約
/// - 後: `ops` の後ろに、刻んだ線・線を消す塗り・文字の並びを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
fn group_box(ops: &mut Vec<Op>, whole: Area, label: &Label, paints: Paints) {
    let line = Area { top: label.size.height.wrapping_div(2), ..whole };
    edge(ops, line, Color::Shadow3d, Color::Hilight3d);
    edge(ops, nested(line, 1), Color::Hilight3d, Color::Shadow3d);
    if !label.text.is_empty() {
        let right = GROUP_TEXT.saturating_add(label.size.width).saturating_add(GROUP_GAP);
        ops.push(Op::Brush(Area { left: GROUP_TEXT.saturating_sub(GROUP_GAP), top: 0, right, bottom: label.size.height }, paints.brush));
        write(ops, label, (GROUP_TEXT, 0), paints.text, Smoothing::Font);
    }
}

/// コンボボックスの縁とボタン。
///
/// # 契約
/// - 後: `ops` の後ろに、縁・内の塗り・ボタン・三角の並びを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
fn combo_box(ops: &mut Vec<Op>, whole: Area, brush: Hgdi, enabled: bool, triangle: Arrow) {
    let inside = sunken(ops, whole);
    ops.push(Op::Brush(inside, brush));
    let button = Area { left: inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
    ops.push(Op::Fill(button, rgb(Color::Face3d)));
    edge(ops, button, Color::Light3d, Color::DarkShadow3d);
    edge(ops, nested(button, 1), Color::Hilight3d, Color::Shadow3d);
    let at = (button.left.saturating_add(triangle.at.0), button.top.saturating_add(triangle.at.1));
    if enabled {
        arrow(ops, at, triangle.rows, Color::ButtonText);
    } else {
        arrow(ops, (at.0.saturating_add(1), at.1.saturating_add(1)), triangle.rows, Color::Hilight3d);
        arrow(ops, at, triangle.rows, Color::Shadow3d);
    }
}

/// `rows` 行の下向きの三角を、左上 `at` に描く。
///
/// # 契約
/// - 後: `ops` の後ろに行ごとの塗りを足した @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ops
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(&mut Vec<Op>, (i64, i64), i64, Color))]
fn arrow(ops: &mut Vec<Op>, at: (i64, i64), rows: i64, ink: Color) {
    let width = rows.saturating_mul(2).saturating_sub(1);
    for row in 0..rows {
        let (left, top) = (at.0.saturating_add(row), at.1.saturating_add(row));
        let right = at.0.saturating_add(width).saturating_sub(row);
        ops.push(Op::Fill(Area { left, top, right, bottom: top.saturating_add(1) }, rgb(ink)));
    }
}

/// 左の余白 `left` の Edit の、全体を選んだ文字 `label` の背景。
///
/// # 契約
/// - 後: 文字の左端から幅より 1 だけ広い、行の高さの矩形 @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
pub const fn chosen_area(label: &Label, left: i64) -> Area {
    Area { left, top: 0, right: left.saturating_add(label.size.width).saturating_add(1), bottom: label.size.height }
}

/// 左の余白 `left` の Edit の、全体の寸法が `size` の文字の、始めから幅 `before` の所のキャレット。
///
/// # 契約
/// - 後: 幅 1、行の高さの矩形 @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[must_use]
pub const fn caret_area(size: TextSize, left: i64, before: i64) -> Area {
    let at = left.saturating_add(before);
    Area { left: at, top: 0, right: at.saturating_add(1), bottom: size.height }
}

/// WS_EX_STATICEDGE の縁 (矩形 `area` はウィンドウの全体)。
///
/// # 契約
/// - 後: 上と左が COLOR_3DSHADOW、下と右が COLOR_3DHILIGHT の、幅 1 の縁 @test(sake::guests dlgstart::the_default_host_matches_windows)
#[must_use]
pub fn static_edge(area: Area) -> Vec<Op> {
    let mut ops = Vec::new();
    edge(&mut ops, area, Color::Shadow3d, Color::Hilight3d);
    ops
}

/// 作った様式の RICHEDIT の縁 (矩形 `area` はウィンドウの全体)。
///
/// # 契約
/// - 後: 外から、COLOR_WINDOWFRAME の幅 1 の枠 (WS_BORDER) と、沈んだ幅 2 の縁 (WS_EX_CLIENTEDGE) @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub fn rich_frame(area: Area) -> Vec<Op> {
    let mut ops: Vec<Op> = edges(area).into_iter().map(|part| Op::Fill(part, rgb(Color::WindowFrame))).collect();
    edge(&mut ops, nested(area, 1), Color::Shadow3d, Color::Hilight3d);
    edge(&mut ops, nested(area, 2), Color::DarkShadow3d, Color::Light3d);
    ops
}

/// 進み具合の棒の長さ: 幅 `room` のうち、範囲 `low` から `high` の中の `pos` までの分 (最も近い画素)。
/// 右端の 1 画素には届かない (Windows 実機 guest/sfxpress.golden: 幅 392 の 1・7・33・100 % は 4・27・129・391)。
///
/// # 契約
/// - 後: `room` × (`pos` - `low`) / (`high` - `low`) に最も近い数。`room` - 1 を超えず、範囲が空なら 0 @kani(user_progress_length) @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (範囲に収める)
#[must_use]
pub fn progress_length(room: u32, low: i32, high: i32, pos: i32) -> i64 {
    let Some(whole) = NonZeroU64::new(u64::from(high.abs_diff(low))).filter(|_| low < high) else { return 0 };
    let done = u64::from(pos.clamp(low, high).abs_diff(low));
    let nearest = u64::from(room).saturating_mul(done).saturating_add(whole.get() >> 1) / whole;
    let most = room.saturating_sub(1);
    i64::from(match u32::try_from(nearest) {
        Ok(nearest) => nearest.min(most),
        Err(TryFromIntError { .. }) => most,
    })
}

/// クライアントの大きさ `(width, height)` の、滑らかな進み具合の棒の絵。棒は縁から 1 だけ内にある。
///
/// # 契約
/// - 後: 全体が COLOR_3DFACE で、棒の長さ `length` が COLOR_HIGHLIGHT @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[must_use]
pub fn progress_ops((width, height): (u32, u32), length: i64) -> Vec<Op> {
    let whole = Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) };
    let mut ops = vec![Op::Fill(whole, rgb(Color::Face3d))];
    if length > 0 {
        ops.push(Op::Fill(Area { right: length.saturating_add(1), ..nested(whole, 1) }, rgb(Color::Highlight)));
    }
    ops
}

/// 大きさ `(width, height)` のコントロールの絵の並び。
///
/// # 契約
/// - 後: モジュールの説明の形の、描く順の並び @test(sake::guests dxmenu::the_default_host_matches_windows) @test(the_edge_gives_the_corners_to_the_lower_right)
///
/// 篩型で絞らない: 大きさはどの値でも (飽和する)
#[must_use]
pub fn ops(look: Look, (width, height): (u32, u32), label: &Label, paints: Paints) -> Vec<Op> {
    let whole = Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) };
    let mut ops = Vec::new();
    match look {
        Look::Push { default, shown, enabled } => push_button(&mut ops, whole, label, paints, default, shown, enabled),
        Look::Check { shown, enabled, left } => check_box(&mut ops, whole, label, paints, shown, enabled, left),
        Look::Group => group_box(&mut ops, whole, label, paints),
        Look::Text(align) => {
            ops.push(Op::Brush(whole, paints.brush));
            write(&mut ops, label, (aligned(align, whole, label), 0), paints.text, Smoothing::Font);
        }
        Look::Combo { enabled, arrow } => combo_box(&mut ops, whole, paints.brush, enabled, arrow),
        Look::EditBack => ops.push(Op::Brush(whole, paints.brush)),
        Look::EditChosen { left } => {
            ops.push(Op::Fill(chosen_area(label, left), rgb(Color::Highlight)));
            write(&mut ops, label, (left, 0), rgb(Color::HighlightText), Smoothing::Font);
        }
        Look::Etched => {}
        Look::Filled(color) => ops.push(Op::Fill(whole, rgb(color))),
        Look::Outlined(color) => ops.extend(edges(whole).map(|part| Op::Fill(part, rgb(color)))),
        Look::Image(bitmap) => ops.push(Op::Bitmap((0, 0), bitmap)),
        Look::EditText { enabled, left } => write(&mut ops, label, (left, 0), if enabled { paints.text } else { rgb(Color::GrayText) }, Smoothing::Font),
    }
    ops
}

/// 文字 `text` の接頭の & を解いたもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mnemonic {
    /// & を除いた文字。
    pub text: Vec<u8>,
    /// 下線を引く文字の、`text` の中のバイトの範囲。
    pub marked: Option<(usize, usize)>,
}

/// 文字 `text` の接頭の & を解く: & は消えて次の文字に下線、&& は一つの & になる。`lead` は二バイトの文字の先頭のバイトか。
///
/// # 契約
/// - 後: & を除いた文字と、最後に & の付いた文字のバイトの範囲 @test(ampersands_mark_the_next_letter) @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[must_use]
pub fn mnemonic<L: Fn(u8) -> bool>(text: &[u8], lead: L) -> Mnemonic {
    let mut found = Mnemonic::default();
    let mut rest = text.iter().copied();
    let mut marked = false;
    while let Some(byte) = rest.next() {
        if byte == b'&' && !marked {
            marked = true;
            continue;
        }
        let from = found.text.len();
        found.text.push(byte);
        if lead(byte) && let Some(trail) = rest.next() {
            found.text.push(trail);
        }
        if marked && byte != b'&' {
            found.marked = Some((from, found.text.len()));
        }
        marked = false;
    }
    found
}

#[cfg(test)]
mod tests;
