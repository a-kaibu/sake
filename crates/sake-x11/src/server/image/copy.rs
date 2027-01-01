//! `CopyArea` と `CopyPlane`: pixmap かウィンドウの画素を写す。`CopyPlane` は写し元の一つの面のビットで、GC の前景と背景を選ぶ。
//!
//! ウィンドウから写すときは、見えている所だけが写し元になる (子と上のウィンドウに覆われた所は無い。subwindow-mode は
//! ClipByChildren だけを受ける)。写し元の無い所は、写し先がウィンドウなら背景で塗り、`GraphicsExposure` で知らせる。
//! ウィンドウの間で写すと、写した所の文字も一緒に動く。

use sake_geom::{Point, Rect, Size};
use sake_num::Clamped as _;

use super::super::draw::{Drawable, Written, clipped};
use super::super::id::{ContextId, PixmapId, WindowId};
use super::super::screen::Background;
use super::super::{Client, Code, Fail, Server};
use super::{Picture, placed};
use crate::region::Region;
use crate::wire::Fields;

/// 写し元: 写し元の座標の画素と、読める所。
struct Source {
    picture: Picture,
    available: Region,
    /// ウィンドウから写すときの、読める所にある文字。
    written: Vec<Written>,
}

/// 写し元の画素から、写す画素を作る方法。
#[derive(Clone, Copy)]
enum Take {
    /// そのまま写す (`CopyArea`)。
    Whole,
    /// この面のビットが立っていれば前景、いなければ背景 (`CopyPlane`)。
    Plane(u32),
}

impl Take {
    /// 出来事に書く要求の番号。
    const fn opcode(self) -> u8 {
        match self {
            Take::Whole => 62,
            Take::Plane(_) => 63,
        }
    }
}

/// 写しの要求の、二つの要求に共通の欄。
struct Wanted {
    source: u32,
    destination: u32,
    context: ContextId,
    from: Point<i32>,
    to: Point<i32>,
    size: Size<i32>,
}

impl Wanted {
    fn read(fields: &mut Fields<'_>) -> Result<Wanted, Fail> {
        let source = fields.u32()?;
        let destination = fields.u32()?;
        let context = ContextId(fields.u32()?);
        let from = fields.point()?;
        let to = fields.point()?;
        let size = fields.size()?;
        Ok(Wanted { source, destination, context, from, to, size })
    }
}

impl Server {
    pub(in crate::server) fn copy_area(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let wanted = Wanted::read(fields)?;
        fields.done()?;
        self.copy(client, &wanted, Take::Whole)
    }

    pub(in crate::server) fn copy_plane(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let wanted = Wanted::read(fields)?;
        let plane = fields.u32()?;
        fields.done()?;
        self.copy(client, &wanted, Take::Plane(plane))
    }

    fn copy(&mut self, client: Client, wanted: &Wanted, take: Take) -> Result<(), Fail> {
        let &Wanted { source, destination, context, from, to, size } = wanted;
        let (target, context) = self.drawing(destination, context)?;
        let (origin, depth) = self.paintable(source)?;
        match take {
            Take::Whole => {
                if depth != context.depth {
                    return Err(Fail::Error(Code::Match, 0));
                }
            }
            // 面は、写し元の深さの中の一つのビット。
            Take::Plane(plane) => {
                if !plane.is_power_of_two() || plane.ilog2() >= u32::from(depth) {
                    return Err(Fail::Error(Code::Value, plane));
                }
            }
        }
        let asked = Region::new(placed(from, size));
        let Source { picture, available, written } = match origin {
            Drawable::Pixmap => {
                let picture = self.picture(PixmapId(source))?.clone();
                let available = asked.intersection(&Region::new(picture.bounds()));
                Source { picture, available, written: Vec::new() }
            }
            Drawable::Window(window) => self.window_source(window, &asked)?,
        };
        let shift = Point { x: to.x.saturating_sub(from.x), y: to.y.saturating_sub(from.y) };
        let back = Point { x: shift.x.saturating_neg(), y: shift.y.saturating_neg() };
        let drawn = available.moved(shift).intersection(&clipped(&context, placed(to, size)));
        let paint = context.paint;
        let read = |point: Point<i32>| {
            let found = picture.read(Point { x: point.x.saturating_add(back.x), y: point.y.saturating_add(back.y) });
            match take {
                Take::Whole => found,
                Take::Plane(plane) if found & plane != 0 => paint.foreground,
                Take::Plane(_) => paint.background,
            }
        };
        // 写し元の計算できない所は、写し先でも計算できない。
        let unknown = picture.unknown.moved(shift).intersection(&drawn);
        let inside = match target {
            Drawable::Pixmap => {
                let into = self.picture(PixmapId(destination))?;
                into.draw(&drawn, context.paint, read)?;
                into.lose(&unknown);
                Region::new(into.bounds())
            }
            Drawable::Window(window) => {
                self.image_over(window, &context, &drawn, take.opcode())?;
                self.ink(window, &drawn, context.paint, read)?;
                self.smudge(window, &unknown);
                if matches!(take, Take::Whole) {
                    self.carry(window, written, shift, &drawn);
                }
                let visible = self.windows.visible(window);
                Region::covering(&self.local(window, &visible))
            }
        };
        let missing = clipped(&context, placed(to, size)).intersection(&inside).subtract(&available.moved(shift));
        if let Drawable::Window(window) = target {
            self.repaint_missing(window, &missing)?;
        }
        if context.paint.exposures {
            self.copied((client, take.opcode()), destination, missing.rects());
        }
        Ok(())
    }

    /// ウィンドウの `asked` (ウィンドウの中の座標) の写し元。
    fn window_source(&self, window: WindowId, asked: &Region) -> Result<Source, Fail> {
        let found = self.windows.get(window).ok_or(Fail::Error(Code::Drawable, window.0))?;
        let size = Size { width: u16::clamped(found.size.width), height: u16::clamped(found.size.height) };
        let visible = self.windows.visible(window);
        let available = Region::covering(&self.local(window, &visible)).intersection(asked);
        let picture = self.pixels.cut(self.windows.origin(window), size, &available)?;
        let mut written = Vec::new();
        for text in &found.written {
            if !Region::new(text.area).intersection(&available).is_empty() {
                written.push(text.clone());
            }
        }
        Ok(Source { picture, available, written })
    }

    /// 写し元の文字を、写した先 `drawn` に掛かるものだけ `window` に置く。
    fn carry(&mut self, window: WindowId, written: Vec<Written>, shift: Point<i32>, drawn: &Region) {
        let mut moved = Vec::new();
        for text in written {
            let area = text.area.wrapped(shift);
            if !self.seen(window, &Region::new(area).intersection(drawn)).is_empty() {
                moved.push(Written { area, ..text });
            }
        }
        if let Some(window) = self.windows.get_mut(window) {
            for written in moved {
                if !window.written.contains(&written) {
                    window.written.push(written);
                }
            }
        }
    }

    /// 写し元の無かった所 `missing` は、背景を持つウィンドウでは背景で塗り直す。
    fn repaint_missing(&mut self, window: WindowId, missing: &Region) -> Result<(), Fail> {
        let background = self.windows.get(window).map(|window| window.background);
        if missing.is_empty() || matches!(background, None | Some(Background::None)) {
            return Ok(());
        }
        self.cover(window, missing);
        let area = self.seen(window, missing);
        self.lay_background(window, &area)
    }

    /// `CopyArea` の後の知らせ。`missing` は、写し元が無くて写せなかった所。
    fn copied(&mut self, (client, opcode): (Client, u8), drawable: u32, missing: &[Rect<i32>]) {
        if missing.is_empty() {
            // NoExposure。
            self.event(client, 14, 0, |out| out.u32(drawable).u16(0).u8(opcode));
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
                    .u8(opcode)
            });
        }
    }
}
