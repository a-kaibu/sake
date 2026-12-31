//! 塗りと文字の要求。

use sake_geom::Rect;
use crate::font::Face;
use crate::region::Region;
use crate::server::{Code, Fail, Server, Unsupported};
use crate::server::draw::{Drawable, clipped};
use crate::server::id::{ContextId, FontId, PixmapId, WindowId};
use crate::server::screen::Background;
use crate::server::resource::{Context, Function, Resource};
use crate::wire::Fields;
use super::{at_most, rectangles};

impl Server {
    pub(super) fn clear_area(&mut self, exposures: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let at = fields.point()?;
        let size = fields.size()?;
        fields.done()?;
        at_most(u32::from(exposures), 1)?;
        let window = self.window(id)?;
        if window.input_only {
            return Err(Fail::Error(Code::Match, id.0));
        }
        // 幅か高さの 0 は、ウィンドウの端まで。
        let end = |start: i32, length: i32, whole: i32| if length == 0 { whole } else { start.saturating_add(length).min(whole) };
        let area = Rect { left: at.x.max(0), top: at.y.max(0), right: end(at.x, size.width, window.size.width), bottom: end(at.y, size.height, window.size.height) };
        if area.left >= area.right || area.top >= area.bottom {
            return Ok(());
        }
        let area = Region::new(area);
        // 背景が無ければ、画素は変わらない。
        if self.windows.get(id).is_some_and(|window| window.background != Background::None) {
            self.cover(id, &area);
            let seen = self.seen(id, &area);
            self.lay_background(id, &seen)?;
        }
        if exposures == 1 {
            let local = self.local(id, &self.seen(id, &area));
            self.expose_events(id, &local);
        }
        Ok(())
    }

    pub(super) fn fill_rectangles(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let context = ContextId(fields.u32()?);
        let areas = rectangles(fields)?;
        let (target, context) = self.drawing(drawable, context)?;
        self.paint(target, drawable, &context, &areas, 70)
    }

    /// 要求 `opcode` の塗る長方形を `target` に置く。
    pub(in crate::server) fn paint(&mut self, target: Drawable, drawable: u32, context: &Context, areas: &[Rect<i32>], opcode: u8) -> Result<(), Fail> {
        if target == Drawable::Pixmap {
            return self.fill_picture(PixmapId(drawable), context, areas);
        }
        if let Drawable::Window(window) = target {
            // 文字を消すかは合わせ方で決まる。画素はどの合わせ方でも変わる。
            let covers = match context.function {
                Function::Copy | Function::Replace => true,
                Function::Keep => false,
                Function::Mix => return Err(Fail::Unsupported(Unsupported::Argument(opcode))),
            };
            for &area in areas {
                let drawn = clipped(context, area);
                if covers {
                    self.cover(window, &drawn);
                }
                // 模様の塗りの画素は持たない。
                if context.paint.solid {
                    self.ink(window, &drawn, context.paint, |_| context.paint.foreground)?;
                } else {
                    self.smudge(window, &drawn);
                }
            }
        }
        Ok(())
    }

    pub(super) fn image_text(&mut self, length: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let context = ContextId(fields.u32()?);
        let at = fields.point()?;
        let text = fields.bytes(usize::from(length))?;
        fields.end()?;
        let (Drawable::Window(window), context) = self.drawing(drawable, context)? else { return Err(Fail::Unsupported(Unsupported::Argument(76))) };
        if context.font.and_then(|font| self.resources.font(font)) == Some(Face::Cursor) {
            return Err(Fail::Unsupported(Unsupported::Argument(76)));
        }
        // ImageText は字の囲みを背景の色で塗ってから書く。
        self.cover(window, &clipped(&context, crate::server::draw::area(at, text)));
        self.write(window, &context, at, text);
        Ok(())
    }

    pub(super) fn poly_text(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let id = ContextId(fields.u32()?);
        let mut at = fields.point()?;
        let (Drawable::Window(window), mut context) = self.drawing(drawable, id)? else { return Err(Fail::Unsupported(Unsupported::Argument(74))) };
        // PolyText は下の画素と合わせて描くので、GXcopy でなければ文字が読めるかが分からない。
        if context.function != Function::Copy {
            return Err(Fail::Unsupported(Unsupported::Argument(74)));
        }
        // 残りが 1 バイトなら詰め物。
        while fields.remaining() >= 2 {
            let length = fields.u8()?;
            if length == u8::MAX {
                // 字形の切り替え。番号はいつも上位のバイトから。
                let font = FontId(u32::from_be_bytes(fields.array()?));
                if self.resources.font(font).is_none() {
                    return Err(Fail::Error(Code::Font, font.0));
                }
                context.font = Some(font);
                self.resources.insert(id.0, Resource::Context(context.clone()));
                continue;
            }
            let delta = i8::from_ne_bytes([fields.u8()?]);
            let text = fields.bytes(usize::from(length))?;
            if context.font.and_then(|font| self.resources.font(font)) == Some(Face::Cursor) {
                return Err(Fail::Unsupported(Unsupported::Argument(74)));
            }
            at.x = at.x.saturating_add(i32::from(delta));
            self.write(window, &context, at, text);
            at.x = at.x.saturating_add(crate::server::draw::area(at, text).right.saturating_sub(at.x));
        }
        Ok(())
    }
}
