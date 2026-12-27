//! ScrollBar クラスのコントロールの形と当たりと絵 (Windows 実機 guest/scrollctl.golden・guest/scrollmsg.golden)。
//!
//! 座標はコントロールの左上が原点。縦の棒は長さが高さで太さが幅、横の棒はその逆。

pub mod glyph;
pub mod press;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, Clamped as _, OrAbsent as _, Ratio, mul_div};

use crate::scroll::Range;
use glyph::Toward;

/// 矢印の一番の長さ (SM_CYVSCROLL)。
const ARROW: i32 = 17;
/// ページの無い棒のつまみの長さ (SM_CYVTHUMB)。
const PLAIN_THUMB: i32 = 17;
/// ページのある棒の一番短いつまみ。
const LEAST_THUMB: i32 = 8;

/// 棒の向きと大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 大きさ (画素)。
    pub size: Size<i32>,
    /// 縦の棒 (SBS_VERT) か。
    pub vertical: bool,
}

/// 棒の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Part {
    /// 上か左の矢印 (SB_LINEUP)。
    Less,
    /// つまみより手前の溝 (SB_PAGEUP)。
    PageLess,
    /// つまみ。
    Thumb,
    /// つまみより先の溝 (SB_PAGEDOWN)。
    PageMore,
    /// 下か右の矢印 (SB_LINEDOWN)。
    More,
}

/// 塗りの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// COLOR_3DFACE。
    Face,
    /// COLOR_3DLIGHT。
    Light,
    /// COLOR_3DHIGHLIGHT。
    Highlight,
    /// COLOR_3DSHADOW。
    Shadow,
    /// COLOR_3DDKSHADOW。
    Dark,
    /// COLOR_BTNTEXT。
    Text,
    /// 溝 (WM_CTLCOLORSCROLLBAR の答えのブラシ)。
    Track,
}

/// 塗り一つ。
pub type Fill = (Rect<i32>, Paint);

impl Shape {
    /// 長さ。
    #[must_use]
    pub const fn length(self) -> i32 {
        if self.vertical { self.size.height } else { self.size.width }
    }

    /// 太さ。
    #[must_use]
    pub const fn thickness(self) -> i32 {
        if self.vertical { self.size.width } else { self.size.height }
    }

    /// 矢印の長さ: 長さの半分まで。
    #[must_use]
    pub const fn arrow(self) -> i32 {
        let half = self.length() / 2;
        if half < ARROW { half } else { ARROW }
    }

    /// 長さの向きに `from` から `to` まで、太さいっぱいの矩形。
    #[must_use]
    pub const fn band(self, span: Span) -> Rect<i32> {
        let Span { from, to } = span;
        if self.vertical {
            Rect { left: 0, top: from, right: self.size.width, bottom: to }
        } else {
            Rect { left: from, top: 0, right: to, bottom: self.size.height }
        }
    }

    /// 点の長さの向きの座標。
    #[must_use]
    pub const fn along(self, pt: Point<i32>) -> i32 {
        if self.vertical { pt.y } else { pt.x }
    }
}

/// 長さの向きの区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 始め。
    pub from: i32,
    /// 終わりの次。
    pub to: i32,
}

/// つまみの区間。溝に入らなければ `None`。
///
/// 動けないつまみ (範囲を置いていない棒や、ページが範囲より大きい棒) は、MulDiv の 0 で割った -1 の位置にある。
#[must_use]
pub fn thumb(shape: Shape, range: Range) -> Option<Span> {
    let arrow = shape.arrow();
    let track = shape.length().saturating_sub(arrow.saturating_mul(2));
    let count = range.max.saturating_sub(range.min).saturating_add(1);
    let page = i32::clamped(range.page);
    let movable = if page > 0 { count.saturating_sub(page) } else { count.saturating_sub(1) };
    let length = match page {
        0 => PLAIN_THUMB,
        _ if movable <= 0 => track,
        _ => mul_div(track, Ratio { num: page, den: count }).max(LEAST_THUMB),
    };
    if length < LEAST_THUMB || track < length {
        return None;
    }
    let free = track.saturating_sub(length);
    let offset = match movable {
        ..=0 => -1,
        _ => mul_div(free, Ratio { num: range.pos.saturating_sub(range.min), den: movable }),
    };
    let from = arrow.saturating_add(offset);
    Some(Span { from, to: from.saturating_add(length) })
}

/// つまみを点 `pt` で掴んだときの、つまみの始めから点までの長さ。つまみが無ければ 0。
#[must_use]
pub fn grab(shape: Shape, range: Range, pt: Point<i32>) -> i32 {
    thumb(shape, range).map(|span| shape.along(pt).saturating_sub(span.from)).absent(Absent::NotFound, 0)
}

/// 始めから `grab` の所を掴んだつまみを、点 `pt` まで動かした棒の位置 (nTrackPos)。指す点が棒から遠ければ、つまみは動かす前の
/// 所へ戻る (Windows 実機 guest/scrollmsg.golden の drag)。
#[must_use]
pub fn dragged_to(shape: Shape, range: Range, (pt, grab): (Point<i32>, i32)) -> i32 {
    let from = if near(shape, pt) { shape.along(pt).saturating_sub(grab) } else { thumb(shape, range).map(|span| span.from).absent(Absent::NotFound, 0) };
    dragged(shape, range, from)
}

/// ドラッグで指す点が棒の近くか: 太さの向きに太さの 8 倍、長さの向きに 2 倍まで離れた所。
const fn near(shape: Shape, pt: Point<i32>) -> bool {
    let (across, along) = if shape.vertical { (pt.x, pt.y) } else { (pt.y, pt.x) };
    let thickness = shape.thickness();
    let side = thickness.saturating_mul(8);
    let ends = thickness.saturating_mul(2);
    across >= side.saturating_neg() && across < thickness.saturating_add(side) && along >= ends.saturating_neg() && along < shape.length().saturating_add(ends)
}

/// フォーカスを持つ棒の、つまみの中で点滅するキャレットの矩形。つまみが無ければ `None`。
#[must_use]
pub fn caret(shape: Shape, range: Range) -> Option<Rect<i32>> {
    let Rect { left, top, right, bottom } = shape.band(thumb(shape, range)?);
    Some(Rect { left: left.saturating_add(2), top: top.saturating_add(2), right: right.saturating_sub(2), bottom: bottom.saturating_sub(2) })
}

/// 灰色のキャレットが反転する画素: `area` の中の、座標の和が奇数のもの。
#[must_use]
pub fn gray(area: Rect<i32>) -> Vec<Rect<i32>> {
    let Rect { left, top, right, bottom } = area;
    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            if (x ^ y) & 1 == 1 {
                pixels.push(Rect { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) });
            }
        }
    }
    pixels
}

/// つまみを `from` の位置へ動かした棒の位置 (nTrackPos)。
#[must_use]
pub fn dragged(shape: Shape, range: Range, from: i32) -> i32 {
    let arrow = shape.arrow();
    let Some(span) = thumb(shape, range) else { return range.pos };
    let free = shape.length().saturating_sub(arrow.saturating_mul(2)).saturating_sub(span.to.saturating_sub(span.from));
    let page = i32::clamped(range.page);
    let movable = range.max.saturating_sub(range.min).saturating_add(1).saturating_sub(page.max(1));
    if free <= 0 || movable <= 0 {
        return range.min;
    }
    let offset = from.saturating_sub(arrow).clamp(0, free);
    range.min.saturating_add(mul_div(offset, Ratio { num: movable, den: free }))
}

/// 点 `pt` の部分。棒の外とつまみの無い溝は `None`。
#[must_use]
pub fn hit(shape: Shape, range: Range, pt: Point<i32>) -> Option<Part> {
    let inside = pt.x >= 0 && pt.y >= 0 && pt.x < shape.size.width && pt.y < shape.size.height;
    let at = shape.along(pt);
    let arrow = shape.arrow();
    if !inside {
        None
    } else if at < arrow {
        Some(Part::Less)
    } else if at >= shape.length().saturating_sub(arrow) {
        Some(Part::More)
    } else {
        thumb(shape, range).map(|span| if at < span.from { Part::PageLess } else if at < span.to { Part::Thumb } else { Part::PageMore })
    }
}

/// 浮き出た縁のある面 (矢印の箱とつまみ)。
fn raised(fills: &mut Vec<Fill>, area: Rect<i32>) {
    let Rect { left, top, right, bottom } = area;
    let ring = |fills: &mut Vec<Fill>, inset: i32, upper: Paint, lower: Paint| {
        let (left, top) = (left.saturating_add(inset), top.saturating_add(inset));
        let (right, bottom) = (right.saturating_sub(inset), bottom.saturating_sub(inset));
        if right <= left || bottom <= top {
            return;
        }
        fills.push((Rect { left, top, right, bottom: top.saturating_add(1) }, upper));
        fills.push((Rect { left, top, right: left.saturating_add(1), bottom }, upper));
        fills.push((Rect { left, top: bottom.saturating_sub(1), right, bottom }, lower));
        fills.push((Rect { left: right.saturating_sub(1), top, right, bottom }, lower));
    };
    fills.push((area, Paint::Face));
    ring(fills, 0, Paint::Light, Paint::Dark);
    ring(fills, 1, Paint::Highlight, Paint::Shadow);
}

/// 矢印の部分の箱の範囲と向き。矢印でなければ `None`。
const fn arrow_box(shape: Shape, part: Part) -> Option<(Rect<i32>, Toward)> {
    let arrow = shape.arrow();
    let (span, toward) = match part {
        Part::Less => (Span { from: 0, to: arrow }, if shape.vertical { Toward::Up } else { Toward::Left }),
        Part::More => (Span { from: shape.length().saturating_sub(arrow), to: shape.length() }, if shape.vertical { Toward::Down } else { Toward::Right }),
        Part::PageLess | Part::Thumb | Part::PageMore => return None,
    };
    Some((shape.band(span), toward))
}

/// 押していない矢印の箱の塗り。
#[must_use]
pub fn resting_arrow(shape: Shape, part: Part, disabled: bool) -> Vec<Fill> {
    let Some((area, toward)) = arrow_box(shape, part) else { return Vec::new() };
    let mut fills = Vec::new();
    raised(&mut fills, area);
    let shades: &[(i32, Paint)] = if disabled { &[(1, Paint::Highlight), (0, Paint::Shadow)] } else { &[(0, Paint::Text)] };
    for &(by, paint) in shades {
        for run in glyph::runs(toward, area) {
            fills.push((moved(run, by), paint));
        }
    }
    fills
}

/// 右下へ `by` 画素ずらした矩形。
const fn moved(area: Rect<i32>, by: i32) -> Rect<i32> {
    Rect { left: area.left.saturating_add(by), top: area.top.saturating_add(by), right: area.right.saturating_add(by), bottom: area.bottom.saturating_add(by) }
}

/// 棒の全体の塗り。`disabled` (WS_DISABLED) の棒はつまみが無く、矢印は灰色。
#[must_use]
pub fn fills(shape: Shape, range: Range, disabled: bool) -> Vec<Fill> {
    let arrow = shape.arrow();
    let end = shape.length().saturating_sub(arrow);
    let mut fills = vec![(shape.band(Span { from: arrow, to: end }), Paint::Track)];
    for part in [Part::Less, Part::More] {
        fills.extend(resting_arrow(shape, part, disabled));
    }
    if !disabled && let Some(span) = thumb(shape, range) {
        raised(&mut fills, shape.band(span));
    }
    fills
}

/// 押している間の矢印の箱: 影の枠の平らな面と、右下へ 1 画素ずれた三角 (guest/scrollmsg.golden の up.drawn)。
#[must_use]
pub fn pressed_arrow(shape: Shape, part: Part) -> Vec<Fill> {
    let Some((area, toward)) = arrow_box(shape, part) else { return Vec::new() };
    let Rect { left, top, right, bottom } = area;
    let mut fills = vec![(area, Paint::Shadow), (Rect { left: left.saturating_add(1), top: top.saturating_add(1), right: right.saturating_sub(1), bottom: bottom.saturating_sub(1) }, Paint::Face)];
    for run in glyph::runs(toward, area) {
        fills.push((moved(run, 1), Paint::Text));
    }
    fills
}

/// 押している間の溝の、色を反転する矩形 (つまみと矢印の間)。
#[must_use]
pub fn pressed_page(shape: Shape, range: Range, part: Part) -> Option<Rect<i32>> {
    let span = thumb(shape, range)?;
    let arrow = shape.arrow();
    match part {
        Part::PageLess => Some(shape.band(Span { from: arrow, to: span.from })),
        Part::PageMore => Some(shape.band(Span { from: span.to, to: shape.length().saturating_sub(arrow) })),
        Part::Less | Part::Thumb | Part::More => None,
    }
}
