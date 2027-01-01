//! `QueryTextExtents` と `QueryBestSize`。

use sake_num::{Absent, OrAbsent as _};

use crate::font::{self, Face};
use crate::server::id::{ContextId, FontId, PixmapId, WindowId};
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::wire::Fields;

/// `QueryBestSize` の、カーソルの大きさを聞く区分。
const CURSOR: u8 = 0;
/// これより小さい敷き詰めの幅は、2 の累乗に切り上げる (Xorg の `fbQueryBestSize`)。
const UNIT: u16 = 32;

impl Server {
    /// `FONTABLE` (字形か GC) の指す字形。字形を選んでいない GC は、始めの字形の `fixed`。
    pub(super) fn fontable(&self, id: u32) -> Result<Face, Fail> {
        match self.resources.context(ContextId(id)) {
            Some(context) => Ok(context.font.and_then(|font| self.resources.font(font)).absent(Absent::Omitted, Face::Fixed)),
            None => self.resources.font(FontId(id)).ok_or(Fail::Error(Code::Font, id)),
        }
    }

    pub(super) fn query_text_extents(&mut self, client: Client, odd: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let halves = fields.remaining() / 2;
        let count = if odd == 0 { halves } else { halves.checked_sub(1).ok_or(Fail::Error(Code::Length, 0))? };
        let mut text = Vec::with_capacity(count);
        for _ in 0..count {
            let [high, low] = fields.array()?;
            text.push(u16::from_be_bytes([high, low]));
        }
        if self.fontable(id)? == Face::Cursor {
            return Err(Fail::Unsupported(Unsupported::Argument(48)));
        }
        let extents = font::extents(&text);
        // 返事の 2 バイト目は描く向き (左から右)。
        self.reply(client, 0, |out| {
            out.i16(i32::from(font::ASCENT))
                .i16(i32::from(font::DESCENT))
                .i16(extents.ascent)
                .i16(extents.descent)
                .u32(extents.width.cast_unsigned())
                .u32(extents.left.cast_unsigned())
                .u32(extents.right.cast_unsigned())
                .zeros(4)
        });
        Ok(())
    }

    pub(super) fn query_best_size(&mut self, client: Client, class: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = fields.u32()?;
        let [width, height] = [fields.u16()?, fields.u16()?];
        fields.done()?;
        if class > 2 {
            return Err(Fail::Error(Code::Value, u32::from(class)));
        }
        let input_only = match self.windows.get(WindowId(drawable)) {
            Some(window) => window.input_only,
            None => self.resources.pixmap(PixmapId(drawable)).map(|_| false).ok_or(Fail::Error(Code::Drawable, drawable))?,
        };
        if class != CURSOR && input_only {
            return Err(Fail::Error(Code::Match, 0));
        }
        let (width, height) = if class == CURSOR {
            (width.min(self.screen.width), height.min(self.screen.height))
        } else if width < UNIT {
            (width.checked_next_power_of_two().filter(|_| width != 0).absent(Absent::Omitted, width), height)
        } else {
            (width, height)
        };
        self.reply(client, 0, |out| out.u16(width).u16(height).zeros(20));
        Ok(())
    }
}
