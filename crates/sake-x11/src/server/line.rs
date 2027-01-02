//! 幅 0 の線の画素 (Xorg の `miZeroLine` の並び) と、それを描く要求 (`PolyLine`・`PolySegment`・`PolyRectangle`・`SetDashes`)。

use sake_geom::{Point, Rect};

use super::draw::{Drawable, clipped};
use super::id::{ContextId, PixmapId};
use super::point::{Sum, points, positioned, shapes};
use super::resource::{Context, Resource};
use super::{Code, Fail, Server, Unsupported};

pub(super) use self::dash::Dashes;
use self::dash::{Ink, Runs, dashed};

mod dash;
mod wide;
use crate::wire::Fields;

/// GC の、線の形を決める属性。
#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub(super) width: u32,
    /// line-style。0 が実線。
    pub(super) style: u32,
    /// cap-style。0 (`NotLast`) は終わりの点を描かない。
    pub(super) cap: u32,
    /// join-style。0 が直角 (`Miter`)。
    pub(super) join: u32,
}

impl Default for Line {
    fn default() -> Line {
        Line { width: 0, style: 0, cap: 1, join: 0 }
    }
}

/// 線を描く要求の中身。
struct Lined<T> {
    target: Drawable,
    drawable: u32,
    context: Context,
    items: Vec<T>,
}

/// 一本の辺。`last` が偽なら `to` の画素を含まない。
#[derive(Clone, Copy, Debug)]
struct Step {
    from: Point<i32>,
    to: Point<i32>,
    last: bool,
}

/// 幅 0 の線の画素を、始めから順に並べる。
///
/// 誤差が丁度半分になる所は、どの向きでも副の向きへ進む (Xvfb の画面は線の偏りを設定しない)。
fn walk(Step { from, to, last }: Step) -> Vec<Point<i32>> {
    let (across, down) = (to.x.saturating_sub(from.x), to.y.saturating_sub(from.y));
    let (width, height) = (i64::from(across.unsigned_abs()), i64::from(down.unsigned_abs()));
    let (step_x, step_y) = (if across < 0 { -1 } else { 1 }, if down < 0 { -1 } else { 1 });
    let tall = height > width;
    let (major, minor) = if tall { (height, width) } else { (width, height) };
    let rise = minor.saturating_mul(2);
    let fall = rise.saturating_sub(major.saturating_mul(2));
    let mut error = rise.saturating_sub(major);
    let mut at = from;
    let mut pixels = Vec::new();
    let count = if last { major.saturating_add(1) } else { major };
    for _ in 0..count {
        pixels.push(at);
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
    pixels
}

/// 画素 `at` を、横に続く所をまとめた長方形の並びに足す。
fn joined(rects: &mut Vec<Rect<i32>>, at: Point<i32>) {
    let pixel = Rect { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
    match rects.last_mut() {
        Some(run) if run.top == pixel.top && run.right == pixel.left => run.right = pixel.right,
        Some(run) if run.top == pixel.top && run.left == pixel.right => run.left = pixel.left,
        _ => rects.push(pixel),
    }
}

impl Server {
    pub(super) fn poly_segment(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_SEGMENT: u8 = 66;
        let (drawable, id, items) = shapes(fields, 8, |fields| Ok((fields.point()?, fields.point()?)))?;
        let (target, context) = self.drawing(drawable, id)?;
        if context.line.width != 0 {
            return self.wide_segments(&Lined { target, drawable, context, items }, POLY_SEGMENT);
        }
        let asked = Lined { target, drawable, context, items };
        let last = asked.context.line.cap != 0;
        let paths: Vec<Vec<Step>> = asked.items.iter().map(|&(from, to)| vec![Step { from, to, last }]).collect();
        self.stroke(&asked, &paths, POLY_SEGMENT)
    }

    pub(super) fn poly_line(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_LINE: u8 = 65;
        let (drawable, id) = positioned(mode, fields)?;
        let (target, context) = self.stroking(drawable, id, POLY_LINE)?;
        let fast = self.fast_clip(target, drawable, &context);
        // 速い描き方は座標を 16 bit に直してから描く。
        let points = points(mode, if fast.is_some() { Sum::Wraps } else { Sum::Widens }, fields)?;
        let paths = [connected(&points, context.line.cap != 0, fast)];
        self.stroke(&Lined { target, drawable, context, items: Vec::<()>::new() }, &paths, POLY_LINE)
    }

    pub(super) fn poly_rectangle(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        const POLY_RECTANGLE: u8 = 67;
        let (drawable, id, items) = shapes(fields, 8, |fields| {
            let (left, top) = (fields.i16()?, fields.i16()?);
            let (width, height) = (fields.u16()?, fields.u16()?);
            Ok(Rect { left, top, right: left.saturating_add_unsigned(width), bottom: top.saturating_add_unsigned(height) })
        })?;
        let (target, context) = self.drawing(drawable, id)?;
        let asked = Lined { target, drawable, context, items };
        if asked.context.line.width != 0 {
            return self.wide_rectangles(&asked, POLY_RECTANGLE);
        }
        let capped = asked.context.line.cap != 0;
        let fast = self.fast_clip(asked.target, asked.drawable, &asked.context);
        let paths: Vec<Vec<Step>> = asked.items.iter().map(|&outline| outlined(outline, capped, fast)).collect();
        self.stroke(&asked, &paths, POLY_RECTANGLE)
    }

    /// 幅のある実線の線分。重なる所は線分ごとに塗る。丸い端と破線は画素の決まりが別。
    fn wide_segments(&mut self, asked: &Lined<(Point<i32>, Point<i32>)>, opcode: u8) -> Result<(), Fail> {
        let Lined { target, drawable, ref context, ref items } = *asked;
        let Line { width, style, cap, .. } = context.line;
        if style != 0 || cap == 2 {
            return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
        }
        let areas: Vec<Rect<i32>> = items.iter().flat_map(|&(from, to)| wide::segment(width, wide::Segment { from, to }, cap == 3)).collect();
        self.paint(target, drawable, context, &areas, opcode)
    }

    /// 幅のある実線で継ぎ目が直角の長方形。他の継ぎ目と破線は折れ線として描くので画素の決まりが別。
    fn wide_rectangles(&mut self, asked: &Lined<Rect<i16>>, opcode: u8) -> Result<(), Fail> {
        let Lined { target, drawable, ref context, ref items } = *asked;
        let Line { width, style, cap, join } = context.line;
        let empty = |rect: &Rect<i16>| rect.left == rect.right && rect.top == rect.bottom;
        if style != 0 || join != 0 || (cap == 2 && items.iter().any(empty)) {
            return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
        }
        let mut areas = Vec::new();
        for rect in items {
            if empty(rect) {
                // 長さ 0 の線分。Xorg はここまでの長方形より先に描く。
                let at = Point { x: i32::from(rect.left), y: i32::from(rect.top) };
                self.paint(target, drawable, context, &wide::segment(width, wide::Segment { from: at, to: at }, cap == 3), opcode)?;
            } else {
                areas.extend(wide::outline(width, *rect));
            }
        }
        self.paint(target, drawable, context, &areas, opcode)
    }

    /// 一続きの線の並び `paths` を、GC の line-style で描く。破線は一続きごとに並びの始めから数える。
    fn stroke<T>(&mut self, lined: &Lined<T>, paths: &[Vec<Step>], opcode: u8) -> Result<(), Fail> {
        let Lined { target, drawable, ref context, .. } = *lined;
        if context.line.style == 0 {
            let mut areas = Vec::new();
            for &step in paths.iter().flatten() {
                let mut rects = Vec::new();
                for at in walk(step) {
                    joined(&mut rects, at);
                }
                areas.append(&mut rects);
            }
            return self.paint(target, drawable, context, &areas, opcode);
        }
        let mut runs = Runs::new();
        for path in paths {
            dashed(&mut runs, path, &context.dashes, context.line.style == 2);
        }
        let mut behind = context.clone();
        behind.paint.foreground = context.paint.background;
        for (ink, areas) in runs {
            let chosen = if ink == Ink::Foreground { context } else { &behind };
            self.paint(target, drawable, chosen, &areas, opcode)?;
        }
        Ok(())
    }

    /// 描く先と、幅 0 の線の GC。幅のある線の画素は、別の決まりで決まる。
    fn stroking(&self, drawable: u32, id: ContextId, opcode: u8) -> Result<(Drawable, Context), Fail> {
        let (target, context) = self.drawing(drawable, id)?;
        if context.line.width != 0 {
            return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
        }
        Ok((target, context))
    }

    pub(super) fn set_dashes(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = ContextId(fields.u32()?);
        let offset = fields.u16()?;
        let count = usize::from(fields.u16()?);
        let lengths = fields.bytes(count)?;
        fields.end()?;
        if count == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        let mut context = self.resources.context(id).cloned().ok_or(Fail::Error(Code::GContext, id.0))?;
        if !context.dashes.set(lengths) {
            return Err(Fail::Error(Code::Value, 0));
        }
        context.dashes.offset = offset;
        self.resources.insert(id.0, Resource::Context(context));
        Ok(())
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
        if !context.paint.solid || context.line.style != 0 {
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

/// 幅 0 の線で `outline` の輪郭を描く辺。閉じた折れ線と同じ。
fn outlined(outline: Rect<i16>, capped: bool, fast: Option<Rect<i32>>) -> Vec<Step> {
    let at = |x: i16, y: i16| Point { x: i32::from(x), y: i32::from(y) };
    let first = at(outline.left, outline.top);
    let corners = [first, at(outline.right, outline.top), at(outline.right, outline.bottom), at(outline.left, outline.bottom), first];
    connected(&corners, capped, fast)
}

/// 幅 0 の線で `points` を順に結ぶ折れ線の辺。
///
/// 各辺の終わりの点は次の辺の始めの点として描く。折れ線の終わりの点は cap-style が `NotLast` でなければ描く。ただし始めの点と
/// 同じなら、Xorg は最後の辺を速い描き方で描けるときだけ描かない (`fbZeroLine`・`fbPolyline32`)。
fn connected(points: &[Point<i32>], capped: bool, fast: Option<Rect<i32>>) -> Vec<Step> {
    let mut steps: Vec<Step> = points.iter().zip(points.iter().skip(1)).map(|(&from, &to)| Step { from, to, last: false }).collect();
    let inside = |point: Point<i32>| fast.is_some_and(|clip| clip.contains(point));
    if capped
        && let (Some(&first), [.., before, end]) = (points.first(), points)
        && (*end != first || !(inside(*before) && inside(*end)))
    {
        steps.push(Step { from: *end, to: *end, last: true });
    }
    steps
}
