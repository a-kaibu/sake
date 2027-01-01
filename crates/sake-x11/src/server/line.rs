//! 幅 0 の線の画素 (Xorg の `miZeroLine` の並び) と、それを描く要求 (`PolyLine`・`PolySegment`・`PolyRectangle`)。

use sake_geom::{Point, Rect};

use super::draw::{Drawable, clipped};
use super::id::{ContextId, PixmapId};
use super::point::{Sum, points};
use super::resource::Context;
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

/// 線を描く要求の中身。
struct Lined<T> {
    target: Drawable,
    drawable: u32,
    context: Context,
    items: Vec<T>,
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
        let asked = self.lined(fields, POLY_SEGMENT, |fields| Ok((fields.point()?, fields.point()?)))?;
        let capped = asked.context.line.cap != 0;
        let areas: Vec<Rect<i32>> = asked.items.into_iter().flat_map(|(from, to)| segment(from, to, capped)).collect();
        self.paint(asked.target, asked.drawable, &asked.context, &areas, POLY_SEGMENT)
    }

    pub(super) fn poly_line(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_LINE: u8 = 65;
        // 座標の読み方は、原点から (0) と前の点から (1)。
        if mode > 1 {
            return Err(Fail::Error(super::Code::Value, u32::from(mode)));
        }
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        let (target, context) = self.thin(drawable, id, POLY_LINE)?;
        let fast = self.fast_clip(target, drawable, &context);
        // 速い描き方は座標を 16 bit に直してから描く。
        let points = points(mode, if fast.is_some() { Sum::Wraps } else { Sum::Widens }, fields)?;
        let areas = connected(&points, context.line.cap != 0, fast);
        self.paint(target, drawable, &context, &areas, POLY_LINE)
    }

    pub(super) fn poly_rectangle(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_RECTANGLE: u8 = 67;
        let asked = self.lined(fields, POLY_RECTANGLE, |fields| {
            let (left, top) = (fields.i16()?, fields.i16()?);
            let (width, height) = (fields.u16()?, fields.u16()?);
            Ok(Rect { left, top, right: left.saturating_add_unsigned(width), bottom: top.saturating_add_unsigned(height) })
        })?;
        let capped = asked.context.line.cap != 0;
        let fast = self.fast_clip(asked.target, asked.drawable, &asked.context);
        let areas: Vec<Rect<i32>> = asked.items.into_iter().flat_map(|outline| outlined(outline, capped, fast)).collect();
        self.paint(asked.target, asked.drawable, &asked.context, &areas, POLY_RECTANGLE)
    }

    /// 線を描く要求の、描く先と GC と、8 バイトずつの図形の並びを読む。
    fn lined<T>(&self, fields: &mut Fields<'_>, opcode: u8, read: fn(&mut Fields<'_>) -> Result<T, Fail>) -> Result<Lined<T>, Fail> {
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        if !fields.remaining().is_multiple_of(8) {
            return Err(Fail::Error(super::Code::Length, 0));
        }
        let mut items = Vec::with_capacity(fields.remaining() / 8);
        while fields.remaining() > 0 {
            items.push(read(fields)?);
        }
        let (target, context) = self.thin(drawable, id, opcode)?;
        Ok(Lined { target, drawable, context, items })
    }

    /// 描く先と、幅 0 の実線の GC。幅のある線と破線の画素は、幅 0 の実線とは別の決まりで決まる。
    pub(super) fn thin(&self, drawable: u32, id: ContextId, opcode: u8) -> Result<(Drawable, Context), Fail> {
        let (target, context) = self.drawing(drawable, id)?;
        if context.line.width != 0 || context.line.style != 0 {
            return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
        }
        Ok((target, context))
    }

    /// Xorg が折れ線を速い描き方 (`fbPolyline32`) で描くときの切り抜きの箱。速い描き方は、実線の塗りで、画素が 8 bit 以上で、切り抜きが一つの長方形のときだけ使う。
    fn fast_clip(&self, target: Drawable, drawable: u32, context: &Context) -> Option<Rect<i32>> {
        const EVERYWHERE: Rect<i32> = Rect { left: -0x1_0000, top: -0x1_0000, right: 0x2_0000, bottom: 0x2_0000 };
        if !context.paint.solid {
            return None;
        }
        let clip = match target {
            Drawable::Pixmap => {
                let pixmap = self.resources.pixmap(PixmapId(drawable)).filter(|pixmap| pixmap.depth != 1)?;
                let size = pixmap.size;
                clipped(context, Rect { left: 0, top: 0, right: i32::from(size.width), bottom: i32::from(size.height) })
            }
            Drawable::Window(window) => {
                let origin = self.windows.origin(window);
                self.seen(window, &clipped(context, EVERYWHERE)).moved(Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() })
            }
        };
        match clip.rects() {
            &[only] => Some(only),
            _ => None,
        }
    }
}

/// 幅 0 の線で `outline` の輪郭を描く画素。閉じた折れ線と同じ。
fn outlined(outline: Rect<i16>, capped: bool, fast: Option<Rect<i32>>) -> Vec<Rect<i32>> {
    let at = |x: i16, y: i16| Point { x: i32::from(x), y: i32::from(y) };
    let first = at(outline.left, outline.top);
    let corners = [first, at(outline.right, outline.top), at(outline.right, outline.bottom), at(outline.left, outline.bottom), first];
    connected(&corners, capped, fast)
}

/// 幅 0 の線で `points` を順に結ぶ折れ線の画素。
///
/// 各辺の終わりの点は次の辺の始めの点として描く。折れ線の終わりの点は cap-style が `NotLast` でなければ描く。ただし始めの点と
/// 同じなら、Xorg は最後の辺を速い描き方で描けるときだけ描かない (`fbZeroLine`・`fbPolyline32`)。
fn connected(points: &[Point<i32>], capped: bool, fast: Option<Rect<i32>>) -> Vec<Rect<i32>> {
    let mut areas = Vec::new();
    for (&from, &to) in points.iter().zip(points.iter().skip(1)) {
        areas.extend(segment(from, to, false));
    }
    let inside = |point: Point<i32>| fast.is_some_and(|clip| clip.contains(point));
    if capped
        && let (Some(&first), [.., before, end]) = (points.first(), points)
        && (*end != first || !(inside(*before) && inside(*end)))
    {
        areas.extend(segment(*end, *end, true));
    }
    areas
}
