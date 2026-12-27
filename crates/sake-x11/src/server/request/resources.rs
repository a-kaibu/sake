//! pixmap とカーソルを作り、資源を捨てる要求。

use sake_geom::Size;
use crate::server::{Client, Code, Fail, Server};
use crate::server::id::{FontId, PixmapId, WindowId};
use crate::server::image::Picture;
use crate::server::resource::{Pixmap, Resource};
use crate::wire::Fields;

impl Server {
    pub(super) fn free(&mut self, fields: &mut Fields<'_>, is: fn(&Resource) -> bool, code: Code) -> Result<(), Fail> {
        let id = fields.u32()?;
        fields.done()?;
        if self.resources.free(id, is) { Ok(()) } else { Err(Fail::Error(code, id)) }
    }

    pub(super) fn create_pixmap(&mut self, client: Client, depth: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let drawable = fields.u32()?;
        let width = fields.u16()?;
        let height = fields.u16()?;
        fields.done()?;
        self.fresh(client, id)?;
        if self.windows.get(WindowId(drawable)).is_none() && self.resources.pixmap(PixmapId(drawable)).is_none() {
            return Err(Fail::Error(Code::Drawable, drawable));
        }
        if width == 0 || height == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        // 接続の返事で知らせた深さ。
        if depth != 1 && depth != 24 {
            return Err(Fail::Error(Code::Value, u32::from(depth)));
        }
        let size = Size { width, height };
        self.resources.insert(id, Resource::Pixmap(Pixmap { depth, size, picture: Picture::new(size, depth) }));
        Ok(())
    }

    /// 深さ 1 の pixmap の形のカーソル。カーソルは画面の木に出ないので、誤りの確かめだけが見える。
    pub(super) fn create_cursor(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let source = fields.u32()?;
        let mask = fields.u32()?;
        // 前景と背景の色 (赤・緑・青)。
        fields.skip(12)?;
        let spot = (fields.u16()?, fields.u16()?);
        fields.done()?;
        self.fresh(client, id)?;
        let pixmap = |pixmap: u32| self.resources.pixmap(PixmapId(pixmap)).ok_or(Fail::Error(Code::Pixmap, pixmap));
        let source = pixmap(source)?;
        let mask = (mask != 0).then(|| pixmap(mask)).transpose()?;
        let shape = |other: &Pixmap| other.depth == 1 && other.size == source.size;
        if source.depth != 1 || mask.is_some_and(|mask| !shape(mask)) || spot.0 > source.size.width || spot.1 > source.size.height {
            return Err(Fail::Error(Code::Match, 0));
        }
        self.resources.insert(id, Resource::Cursor);
        Ok(())
    }

    pub(super) fn create_glyph_cursor(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let source = fields.u32()?;
        let mask = fields.u32()?;
        let source_character = fields.u16()?;
        let mask_character = fields.u16()?;
        // 前景と背景の色。
        fields.skip(12)?;
        fields.done()?;
        self.fresh(client, id)?;
        let face = self.resources.font(FontId(source)).ok_or(Fail::Error(Code::Font, source))?;
        // 0 は形の型を使わない。
        let shape = if mask == 0 { None } else { Some(self.resources.font(FontId(mask)).ok_or(Fail::Error(Code::Font, mask))?) };
        if source_character >= face.glyphs() {
            return Err(Fail::Error(Code::Value, u32::from(source_character)));
        }
        if shape.is_some_and(|shape| mask_character >= shape.glyphs()) {
            return Err(Fail::Error(Code::Value, u32::from(mask_character)));
        }
        self.resources.insert(id, Resource::Cursor);
        Ok(())
    }
}
