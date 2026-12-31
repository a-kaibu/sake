//! pixmap の画素と、それを読み書きする要求 (`PutImage`・`GetImage`・`CopyArea`・pixmap への `PolyFillRectangle`)。
//!
//! 画面は見えている文字の並びで持ち、画素は持たない。クライアントは pixmap に描いた画素を読み戻して重ねるので、pixmap の
//! 画素は持つ。sake が計算できない画素のある所は覚えておき、そこを読む要求は扱わない。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, Clamped as _, OrAbsent as _};

mod picture;

pub(super) use self::picture::{Paint, Picture};
use super::draw::{Drawable, clipped};
use super::id::{ContextId, PixmapId, WindowId};
use super::resource::{Context, Function};
use super::{Client, Code, Fail, Server, Unsupported, VISUAL};
use crate::region::Region;
use crate::wire::Fields;

/// 左上が `at` の長方形。座標は 16 ビット、大きさは 16 ビットの数なので、和は回らない。
const fn placed(at: Point<i32>, size: Size<i32>) -> Rect<i32> {
    Rect { left: 0, top: 0, right: size.width, bottom: size.height }.wrapped(at)
}

/// 長方形の中の `at` の画素の、一行ずつの並びの中の位置。
fn offset(area: Rect<i32>, at: Point<i32>) -> Option<usize> {
    let width = usize::try_from(area.right.saturating_sub(area.left)).ok()?;
    let x = usize::try_from(at.x.saturating_sub(area.left)).ok().filter(|x| *x < width)?;
    let y = usize::try_from(at.y.saturating_sub(area.top)).ok()?;
    Some(y.saturating_mul(width).saturating_add(x))
}

/// 深さ 24 の画素を一つ 4 バイトで並べたもの。
fn words(picture: &Picture, area: Rect<i32>, planes: u32) -> Vec<u8> {
    let mut data = Vec::new();
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            data.extend_from_slice(&(picture.read(Point { x, y }) & planes).to_le_bytes());
        }
    }
    data
}

/// 深さ 1 の画素を一つ 1 ビットで、一行を 32 ビットの倍数にして並べたもの。XYPixmap (1) は、面を選ばなければ何も並べない。
fn packed(picture: &Picture, area: Rect<i32>, format: u8, planes: u32) -> Vec<u8> {
    let mut data = Vec::new();
    if format == 1 && planes & 1 == 0 {
        return data;
    }
    let width = usize::clamped(area.right.saturating_sub(area.left));
    for y in area.top..area.bottom {
        let mut line = vec![0_u8; width.div_ceil(32).saturating_mul(4)];
        for (index, x) in (area.left..area.right).enumerate() {
            if picture.read(Point { x, y }) & planes & 1 != 0
                && let Some(byte) = line.get_mut(index / 8)
            {
                *byte |= 1_u8 << (index % 8);
            }
        }
        data.extend_from_slice(&line);
    }
    data
}

impl Server {
    fn picture(&mut self, id: PixmapId) -> Result<&mut Picture, Fail> {
        self.resources.pixmap_mut(id).map(|pixmap| &mut pixmap.picture).ok_or(Fail::Error(Code::Drawable, id.0))
    }

    /// pixmap への長方形の塗り。
    pub(super) fn fill_picture(&mut self, id: PixmapId, context: &Context, areas: &[Rect<i32>]) -> Result<(), Fail> {
        let paint = context.paint;
        let picture = self.picture(id)?;
        for &area in areas {
            let area = clipped(context, area);
            if paint.solid {
                picture.draw(&area, paint, |_| paint.foreground)?;
            } else {
                picture.lose(&area);
            }
        }
        Ok(())
    }

    pub(super) fn put_image(&mut self, format: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let context = ContextId(fields.u32()?);
        let width = fields.u16()?;
        let height = fields.u16()?;
        let at = fields.point()?;
        let left_pad = fields.u8()?;
        let depth = fields.u8()?;
        fields.skip(2)?;
        let (target, context) = self.drawing(drawable, context)?;
        let deep = context.depth;
        let mismatch = Fail::Error(Code::Match, 0);
        // Bitmap 0、XYPixmap 1、ZPixmap 2。
        let (planes, bits) = match format {
            0 if depth == 1 => (1, 1),
            1 if depth == deep => (usize::from(depth), 1),
            2 if depth == deep && left_pad == 0 => (1, if depth == 1 { 1 } else { 32 }),
            0..=2 => return Err(mismatch),
            _ => return Err(Fail::Error(Code::Value, u32::from(format))),
        };
        if left_pad >= 32 {
            return Err(mismatch);
        }
        // 一行は 32 ビットの倍数。
        let row = usize::from(width).saturating_add(usize::from(left_pad)).saturating_mul(bits).div_ceil(32).saturating_mul(4);
        let length = row.saturating_mul(usize::from(height)).saturating_mul(planes);
        if fields.remaining() != length {
            return Err(Fail::Error(Code::Length, 0));
        }
        let data = fields.bytes(length)?;
        let area = placed(at, Size { width: i32::from(width), height: i32::from(height) });
        let drawn = clipped(&context, area);
        let paint = context.paint;
        // 深さ 1 の並びと Bitmap は、一行の下位のビットから一画素ずつ (接続の返事で知らせた順)。
        let bit = |point: Point<i32>| {
            let inside = offset(area, point).and_then(|index| {
                let x = index.checked_rem(usize::from(width))?.checked_add(usize::from(left_pad))?;
                let y = index.checked_div(usize::from(width))?;
                data.get(y.checked_mul(row)?.checked_add(x / 8)?).map(|byte| u32::from(*byte) >> (x % 8) & 1)
            });
            inside.absent(Absent::PastEnd, 0)
        };
        // 画素は接続の返事で知らせた並び (下位のバイトが先)。長さは確かめたので、描く点の画素は必ずある。
        let word = |point: Point<i32>| {
            let start = offset(area, point).and_then(|index| index.checked_mul(4));
            start.and_then(|start| data.get(start..)).and_then(<[u8]>::first_chunk::<4>).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
        };
        let stencil = |point| if bit(point) == 0 { paint.background } else { paint.foreground };
        // 深さ 1 より深い面ごとの並び (XYPixmap) は、画素にしない。
        let over: Option<&dyn Fn(Point<i32>) -> u32> = match format {
            0 => Some(&stencil),
            _ if depth == 1 => Some(&bit),
            2 => Some(&word),
            _ => None,
        };
        match target {
            Drawable::Pixmap => {
                let picture = self.picture(PixmapId(drawable))?;
                if let Some(over) = over {
                    picture.draw(&drawn, paint, over)
                } else {
                    picture.lose(&drawn);
                    Ok(())
                }
            }
            Drawable::Window(window) => {
                self.image_over(window, &context, &drawn, 72)?;
                if let Some(over) = over {
                    self.ink(window, &drawn, paint, over)
                } else {
                    self.smudge(window, &drawn);
                    Ok(())
                }
            }
        }
    }

    pub(super) fn get_image(&mut self, client: Client, format: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let at = fields.point()?;
        let size = fields.size()?;
        let planes = fields.u32()?;
        fields.done()?;
        // XYPixmap 1、ZPixmap 2。
        if format != 1 && format != 2 {
            return Err(Fail::Error(Code::Value, u32::from(format)));
        }
        let (target, depth) = self.paintable(drawable)?;
        // 深さ 24 の面ごとの並び (XYPixmap) は作れない。
        if depth != 1 && format != 2 {
            return Err(Fail::Unsupported(Unsupported::Argument(73)));
        }
        let area = placed(at, size);
        // ウィンドウは画面の画素を読み、返事にその見た目を書く。pixmap の見た目は None (0)。
        let (picture, area, visual) = match target {
            Drawable::Window(window) => {
                let shown = self.shown_area(window, area).ok_or(Fail::Error(Code::Match, 0))?;
                (&self.pixels, shown, VISUAL)
            }
            Drawable::Pixmap => {
                let picture = &self.resources.pixmap(PixmapId(drawable)).ok_or(Fail::Error(Code::Drawable, drawable))?.picture;
                let inside = picture.bounds();
                if area.left < inside.left || area.top < inside.top || area.right > inside.right || area.bottom > inside.bottom {
                    return Err(Fail::Error(Code::Match, 0));
                }
                (picture, area, 0)
            }
        };
        if !picture.knows(&Region::new(area)) {
            return Err(Fail::Unsupported(Unsupported::Argument(73)));
        }
        let data = if depth == 1 { packed(picture, area, format, planes) } else { words(picture, area, planes) };
        self.reply(client, depth, |out| out.u32(visual).zeros(20).raw(&data));
        Ok(())
    }

    pub(super) fn copy_area(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let source = fields.u32()?;
        let destination = fields.u32()?;
        let context = ContextId(fields.u32()?);
        let from = fields.point()?;
        let to = fields.point()?;
        let size = fields.size()?;
        fields.done()?;
        let (target, context) = self.drawing(destination, context)?;
        let (origin, depth) = self.paintable(source)?;
        if depth != context.depth {
            return Err(Fail::Error(Code::Match, 0));
        }
        // ウィンドウの画素は持たないので、ウィンドウからは写せない。
        let Drawable::Pixmap = origin else { return Err(Fail::Unsupported(Unsupported::Argument(62))) };
        let picture = self.picture(PixmapId(source))?.clone();
        let shift = Point { x: to.x.saturating_sub(from.x), y: to.y.saturating_sub(from.y) };
        let available = Region::new(placed(from, size)).intersection(&Region::new(picture.bounds()));
        let drawn = available.moved(shift).intersection(&clipped(&context, placed(to, size)));
        let inside = match target {
            Drawable::Pixmap => {
                let into = self.picture(PixmapId(destination))?;
                into.draw(&drawn, context.paint, |point| {
                    picture.read(Point { x: point.x.saturating_sub(shift.x), y: point.y.saturating_sub(shift.y) })
                })?;
                // 写し元の計算できない所は、写し先でも計算できない。
                into.lose(&picture.unknown.moved(shift).intersection(&drawn));
                into.bounds()
            }
            Drawable::Window(window) => {
                let read = drawn.moved(Point { x: shift.x.saturating_neg(), y: shift.y.saturating_neg() });
                // 写し元に無い所は、ウィンドウでは背景で塗り直される。背景は持たないので扱わない。
                if !picture.knows(&read) || !Region::new(placed(from, size)).subtract(&available).is_empty() {
                    return Err(Fail::Unsupported(Unsupported::Argument(62)));
                }
                let inside = self.image_over(window, &context, &drawn, 62)?;
                self.ink(window, &drawn, context.paint, |point| picture.read(Point { x: point.x.saturating_sub(shift.x), y: point.y.saturating_sub(shift.y) }))?;
                self.smudge(window, &picture.unknown.moved(shift).intersection(&drawn));
                inside
            }
        };
        if context.paint.exposures {
            let wanted = clipped(&context, placed(to, size)).intersection(&Region::new(inside));
            self.copied(client, destination, wanted.subtract(&available.moved(shift)).rects());
        }
        Ok(())
    }

    /// 画素の画像をウィンドウに重ねる。覆われた文字は消える。返すのはウィンドウの中の全体。
    fn image_over(&mut self, window: WindowId, context: &Context, drawn: &Region, opcode: u8) -> Result<Rect<i32>, Fail> {
        match context.function {
            Function::Copy | Function::Replace => self.cover(window, drawn),
            Function::Keep => {}
            Function::Mix => return Err(Fail::Unsupported(Unsupported::Argument(opcode))),
        }
        let size = self.window(window)?.size;
        Ok(Rect { left: 0, top: 0, right: size.width, bottom: size.height })
    }

    /// `CopyArea` の後の知らせ。`missing` は、写し元が無くて写せなかった所。
    fn copied(&mut self, client: Client, drawable: u32, missing: &[Rect<i32>]) {
        const COPY_AREA: u8 = 62;
        if missing.is_empty() {
            // NoExposure。
            self.event(client, 14, 0, |out| out.u32(drawable).u16(0).u8(COPY_AREA));
            return;
        }
        for (index, rect) in missing.iter().enumerate() {
            let more = u16::clamped(missing.len().saturating_sub(index).saturating_sub(1));
            // GraphicsExposure。
            self.event(client, 13, 0, |out| {
                out.u32(drawable)
                    .i16(rect.left)
                    .i16(rect.top)
                    .i16(rect.right.saturating_sub(rect.left))
                    .i16(rect.bottom.saturating_sub(rect.top))
                    .u16(0)
                    .u16(more)
                    .u8(COPY_AREA)
            });
        }
    }
}
