//! 太い PS_INSIDEFRAME の Rectangle の形。
//!
//! 実機の規則 (insidesweep プローブ 864 通り): 中はペンの太さだけ入った矩形。枠は通常、外側の矩形へ太さだけ入った直角の帯。
//! 幅か高さがちょうどペンの太さで中心線が潰れるときは、残った方向へ平らな端の太い線になる。両方向とも潰れるときは、
//! 中心に置いた丸いペンの点になる。中心線の座標は半幅をそのまま引くので、奇数の太さでは半画素の座標になる。

use core::ops::Range;

use sake_raster::gdi::Rows;
use sake_raster::gdi::figure::{Figure, Segment, Spot};
use sake_raster::gdi::wide::{Cap, Join};

use crate::surface::Area;

#[cfg(test)]
mod tests;

/// 枠の内側の矩形: 四辺から `by` だけ入る。
#[must_use]
pub const fn inset(Area { left, top, right, bottom }: Area, by: i64) -> Area {
    Area { left: left.saturating_add(by), top: top.saturating_add(by), right: right.saturating_sub(by), bottom: bottom.saturating_sub(by) }
}

/// 中心線の長さが残る矩形の枠の、行 `rows` の中の区間。帯同士が重なる小さい矩形では全面。
#[must_use]
pub fn frame_rows(Area { left: l, top: t, right: r, bottom: b }: Area, pen_width: i64, rows: Range<i64>) -> Rows {
    let height = b.saturating_sub(t);
    let mut found = Vec::new();
    for y in t.max(rows.start)..b.min(rows.end) {
        let row = y.saturating_sub(t);
        let mut spans = Vec::new();
        if row < pen_width || row >= height.saturating_sub(pen_width) {
            spans.push((l, r));
        } else {
            let left_end = l.saturating_add(pen_width).min(r);
            let right_start = r.saturating_sub(pen_width).max(l);
            if left_end >= right_start {
                spans.push((l, r));
            } else {
                spans.push((l, left_end));
                spans.push((right_start, r));
            }
        }
        found.push((y, spans));
    }
    found
}

/// 枠を描く形。
#[derive(Debug, PartialEq)]
pub enum Centre {
    /// 中心線が潰れた形: この形を、このキャップと継ぎのペンでなぞる。
    Line(Figure, Cap, Join),
    /// 直角の帯 ([`frame_rows`])。
    Frame,
}

/// 太さ `pen_width` の PS_INSIDEFRAME のペンで描く矩形の形。座標が 28.4 に収まらなければ `None`。
#[must_use]
pub fn centre(area: Area, pen_width: i64) -> Option<Centre> {
    let (width_px, height_px) = (area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top));
    let half = pen_width.saturating_mul(8);
    // ペンの中心線の 28.4 の位置: 始まりの辺から半分だけ内へ (after) か、終わりの辺から半分だけ内へ。
    let after = |value: i64| value.checked_mul(16).and_then(|v| v.checked_add(half));
    let before = |value: i64| value.checked_mul(16).and_then(|v| v.checked_sub(half));
    let along = |from: Spot, to: Spot| Centre::Line(Figure { start: from, segments: vec![Segment::Line(to)], closed: false }, Cap::Flat, Join::Miter(10.0));
    Some(if width_px == pen_width && height_px == pen_width {
        Centre::Line(Figure { start: (after(area.left)?, after(area.top)?), segments: Vec::new(), closed: false }, Cap::Round, Join::Round)
    } else if width_px == pen_width && height_px > pen_width {
        let x = after(area.left)?;
        along((x, after(area.top)?), (x, before(area.bottom)?))
    } else if height_px == pen_width && width_px > pen_width {
        let y = after(area.top)?;
        along((after(area.left)?, y), (before(area.right)?, y))
    } else {
        Centre::Frame
    })
}
