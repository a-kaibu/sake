//! pixmap の画素と、それを読み書きする要求 (`PutImage`・`GetImage`・`CopyArea`・pixmap への `PolyFillRectangle`)。
//!
//! 画面は見えている文字の並びで持ち、画素は持たない。クライアントは pixmap に描いた画素を読み戻して重ねるので、pixmap の
//! 画素は持つ。sake が計算できない画素のある所は覚えておき、そこを読む要求は扱わない。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, Clamped as _, OrAbsent as _};

use super::draw::{Drawable, clipped};
use super::id::{ContextId, PixmapId, WindowId};
use super::resource::{Context, Function};
use super::{Client, Code, Fail, Server, Unsupported};
use crate::region::Region;
use crate::wire::Fields;

/// 画素を持つ pixmap の大きさの上限 (16M 画素、64 MiB)。
const MOST: usize = 1 << 24;
/// 深さ 24 の画素の色の面。
const COLOURS: u32 = 0x00FF_FFFF;

/// GC の、画素の値を決める属性。
#[derive(Clone, Copy, Debug)]
pub(super) struct Paint {
    /// 画素の合わせ方の番号 (0 から 15)。
    pub(super) raster: u32,
    pub(super) planes: u32,
    pub(super) foreground: u32,
    /// 塗り方が前景の一色 (FillSolid)。
    pub(super) solid: bool,
    /// `CopyArea` の後で、写せなかった所を知らせる。
    pub(super) exposures: bool,
}

impl Default for Paint {
    fn default() -> Paint {
        // GXcopy。
        Paint { raster: 3, planes: u32::MAX, foreground: 0, solid: true, exposures: true }
    }
}

impl Paint {
    /// 下の画素 `below` に `over` を合わせた画素。番号の下位の 4 ビットは、(上, 下) が (1,1)・(1,0)・(0,1)・(0,0) のときの結果。
    fn mix(self, over: u32, below: u32) -> u32 {
        let pick = |bit: u32, value: u32| if self.raster & bit != 0 { value } else { 0 };
        let result = pick(1, over & below) | pick(2, over & !below) | pick(4, !over & below) | pick(8, !over & !below);
        (result & self.planes) | (below & !self.planes)
    }

    /// 結果が下の画素の色に依らないか。
    const fn hides_below(self) -> bool {
        // GXclear・GXcopy・GXcopyInverted・GXset。
        matches!(self.raster, 0 | 3 | 12 | 15) && self.planes & COLOURS == COLOURS
    }
}

/// 深さ 24 の pixmap の画素。
#[derive(Clone, Debug)]
pub(super) struct Picture {
    size: Size<u16>,
    /// 一行ずつの画素。何も書いていなければ空で、全ての画素は 0。
    pixels: Vec<u32>,
    /// sake が中身を計算できない所。
    unknown: Region,
}

impl Picture {
    /// 中身を持たない深さ (1) の pixmap は、全体を計算できない所にする。
    pub(super) fn new(size: Size<u16>, depth: u8) -> Picture {
        let unknown = if depth == 24 { Region::default() } else { Region::new(bounds(size)) };
        Picture { size, pixels: Vec::new(), unknown }
    }

    fn bounds(&self) -> Rect<i32> {
        bounds(self.size)
    }

    /// `at` の画素の、並びの中の位置。pixmap の外なら `None`。
    fn index(&self, at: Point<i32>) -> Option<usize> {
        let x = usize::try_from(at.x).ok().filter(|x| *x < usize::from(self.size.width))?;
        let y = usize::try_from(at.y).ok().filter(|y| *y < usize::from(self.size.height))?;
        Some(y.saturating_mul(usize::from(self.size.width)).saturating_add(x))
    }

    fn read(&self, at: Point<i32>) -> u32 {
        self.index(at).and_then(|index| self.pixels.get(index)).copied().absent(Absent::NotFound, 0)
    }

    /// `area` の pixmap の中の各点に `over` の画素を合わせる。
    fn draw(&mut self, area: &Region, paint: Paint, over: impl Fn(Point<i32>) -> u32) -> Result<(), Fail> {
        let area = area.intersection(&Region::new(self.bounds()));
        if area.is_empty() {
            return Ok(());
        }
        if self.pixels.is_empty() {
            let count = usize::from(self.size.width).saturating_mul(usize::from(self.size.height));
            if count > MOST {
                return Err(Fail::Unsupported(Unsupported::Argument(53)));
            }
            self.pixels = vec![0; count];
        }
        if paint.hides_below() {
            self.unknown = self.unknown.subtract(&area);
        }
        for rect in area.rects() {
            for y in rect.top..rect.bottom {
                for x in rect.left..rect.right {
                    let at = Point { x, y };
                    let Some(index) = self.index(at) else { continue };
                    let Some(pixel) = self.pixels.get_mut(index) else { continue };
                    *pixel = paint.mix(over(at), *pixel);
                }
            }
        }
        Ok(())
    }

    /// `area` は中身を計算できない。
    fn lose(&mut self, area: &Region) {
        self.unknown = self.unknown.union(&area.intersection(&Region::new(self.bounds())));
    }

    /// `area` の全ての点の中身が分かるか。
    fn knows(&self, area: &Region) -> bool {
        self.unknown.intersection(area).is_empty()
    }
}

fn bounds(size: Size<u16>) -> Rect<i32> {
    Rect { left: 0, top: 0, right: i32::from(size.width), bottom: i32::from(size.height) }
}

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
        // ウィンドウに置く画像は扱わない。
        let Drawable::Pixmap = target else { return Err(Fail::Unsupported(Unsupported::Argument(72))) };
        let id = PixmapId(drawable);
        let deep = self.resources.pixmap(id).ok_or(Fail::Error(Code::Drawable, drawable))?.depth;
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
        let picture = self.picture(id)?;
        if format == 2 && depth == 24 {
            // 画素は接続の返事で知らせた並び (下位のバイトが先)。
            picture.draw(&drawn, context.paint, |point| {
                // 長さは確かめたので、描く点の画素は必ずある。
                let start = offset(area, point).and_then(|index| index.checked_mul(4));
                start.and_then(|start| data.get(start..)).and_then(<[u8]>::first_chunk::<4>).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
            })
        } else {
            picture.lose(&drawn);
            Ok(())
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
        let (Drawable::Pixmap, 24, 2) = (target, depth, format) else { return Err(Fail::Unsupported(Unsupported::Argument(73))) };
        let picture = &*self.picture(PixmapId(drawable))?;
        let area = placed(at, size);
        let inside = picture.bounds();
        if area.left < inside.left || area.top < inside.top || area.right > inside.right || area.bottom > inside.bottom {
            return Err(Fail::Error(Code::Match, 0));
        }
        if !picture.knows(&Region::new(area)) {
            return Err(Fail::Unsupported(Unsupported::Argument(73)));
        }
        let mut data = Vec::new();
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                data.extend_from_slice(&(picture.read(Point { x, y }) & planes).to_le_bytes());
            }
        }
        // 二つ目の欄は見た目で、pixmap は None (0)。
        self.reply(client, depth, |out| out.u32(0).zeros(20).raw(&data));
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
                self.image_over(window, &context, &drawn)?
            }
        };
        if context.paint.exposures {
            let wanted = clipped(&context, placed(to, size)).intersection(&Region::new(inside));
            self.copied(client, destination, wanted.subtract(&available.moved(shift)).rects());
        }
        Ok(())
    }

    /// 画素の画像をウィンドウに重ねる。覆われた文字は消える。返すのはウィンドウの中の全体。
    fn image_over(&mut self, window: WindowId, context: &Context, drawn: &Region) -> Result<Rect<i32>, Fail> {
        match context.function {
            Function::Copy | Function::Replace => self.cover(window, drawn),
            Function::Keep => {}
            Function::Mix => return Err(Fail::Unsupported(Unsupported::Argument(62))),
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
