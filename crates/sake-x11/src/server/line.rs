//! 幅 0 の線の画素 (Xorg の `miZeroLine` の並び) と、それを描く要求 (`PolySegment`)。

use sake_geom::{Point, Rect};

use super::id::ContextId;
use super::{Fail, Server, Unsupported};
use crate::wire::Fields;

/// GC の、線の形を決める属性。
#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub(super) width: u32,
    /// line-style。0 が実線。
    pub(super) style: u32,
    /// cap-style。0 (`NotLast`) は終わりの点を描かない。
    pub(super) cap: u32,
}

impl Default for Line {
    fn default() -> Line {
        Line { width: 0, style: 0, cap: 1 }
    }
}

/// `from` から `to` への幅 0 の線の画素を、横に続く所をまとめた長方形にする。`last` が偽なら `to` の画素を含まない。
///
/// 誤差が丁度半分になる所は、どの向きでも副の向きへ進む (Xvfb の画面は線の偏りを設定しない)。
fn segment(from: Point<i32>, to: Point<i32>, last: bool) -> Vec<Rect<i32>> {
    let (across, down) = (to.x.saturating_sub(from.x), to.y.saturating_sub(from.y));
    let (width, height) = (i64::from(across.unsigned_abs()), i64::from(down.unsigned_abs()));
    let (step_x, step_y) = (if across < 0 { -1 } else { 1 }, if down < 0 { -1 } else { 1 });
    let tall = height > width;
    let (major, minor) = if tall { (height, width) } else { (width, height) };
    let rise = minor.saturating_mul(2);
    let fall = rise.saturating_sub(major.saturating_mul(2));
    let mut error = rise.saturating_sub(major);
    let mut at = from;
    let mut rects: Vec<Rect<i32>> = Vec::new();
    let count = if last { major.saturating_add(1) } else { major };
    for _ in 0..count {
        let pixel = Rect { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
        match rects.last_mut() {
            Some(run) if run.top == pixel.top && run.right == pixel.left => run.right = pixel.right,
            Some(run) if run.top == pixel.top && run.left == pixel.right => run.left = pixel.left,
            _ => rects.push(pixel),
        }
        let turn = error >= 0;
        error = error.saturating_add(if turn { fall } else { rise });
        if tall {
            at.y = at.y.saturating_add(step_y);
            if turn {
                at.x = at.x.saturating_add(step_x);
            }
        } else {
            at.x = at.x.saturating_add(step_x);
            if turn {
                at.y = at.y.saturating_add(step_y);
            }
        }
    }
    rects
}

impl Server {
    pub(super) fn poly_segment(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_SEGMENT: u8 = 66;
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        if !fields.remaining().is_multiple_of(8) {
            return Err(Fail::Error(super::Code::Length, 0));
        }
        let mut ends = Vec::with_capacity(fields.remaining() / 8);
        while fields.remaining() > 0 {
            ends.push((fields.point()?, fields.point()?));
        }
        let (target, context) = self.drawing(drawable, id)?;
        let line = context.line;
        // 幅のある線と破線の画素は、幅 0 の実線とは別の決まりで決まる。
        if line.width != 0 || line.style != 0 {
            return Err(Fail::Unsupported(Unsupported::Argument(POLY_SEGMENT)));
        }
        let areas: Vec<Rect<i32>> = ends.into_iter().flat_map(|(from, to)| segment(from, to, line.cap != 0)).collect();
        self.paint(target, drawable, &context, &areas, POLY_SEGMENT)
    }
}
