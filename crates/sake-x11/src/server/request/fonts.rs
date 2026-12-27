//! 字形の要求。扱う字形は一つ。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use crate::atom::Atom;
use crate::font::Face;
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::server::id::{ContextId, FontId};
use crate::server::resource::Resource;
use crate::wire::{Fields, pad};
use crate::font;

impl Server {
    pub(super) fn open_font(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let name = fields.bytes(length)?;
        fields.end()?;
        self.fresh(client, id)?;
        let face = font::NAMES.iter().find(|(known, _)| font::matches(name, known.as_bytes())).map(|&(_, face)| face).ok_or(Fail::Error(Code::Name, 0))?;
        self.resources.insert(id, Resource::Font(face));
        Ok(())
    }

    pub(super) fn list_fonts(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let most = usize::from(fields.u16()?);
        let length = usize::from(fields.u16()?);
        let pattern = fields.bytes(length)?;
        fields.end()?;
        let mut names = Vec::new();
        let mut count = 0_u16;
        for (name, _) in font::NAMES {
            if usize::from(count) < most && font::matches(pattern, name.as_bytes()) {
                names.push(u8::clamped(name.len()));
                names.extend_from_slice(name.as_bytes());
                count = count.saturating_add(1);
            }
        }
        self.reply(client, 0, |out| out.u16(count).zeros(22).raw(&names).zeros(pad(names.len())));
        Ok(())
    }

    /// 字形か、字形を持つ GC の寸法を返す。扱う字形は一つなので、どれも同じ返事になる。
    pub(super) fn query_font(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        fields.done()?;
        let face = match self.resources.context(ContextId(id)) {
            // (字形を選んでいない GC は、始めの字形の `fixed`)
            Some(context) => context.font.and_then(|font| self.resources.font(font)).absent(Absent::Omitted, Face::Fixed),
            None => self.resources.font(FontId(id)).ok_or(Fail::Error(Code::Font, id))?,
        };
        if face == Face::Cursor {
            return Err(Fail::Unsupported(Unsupported::Argument(47)));
        }
        let mut properties = Vec::new();
        for (name, value) in font::PROPERTIES {
            let Atom(name) = self.atoms.intern(name.as_bytes()).ok_or(Fail::Unsupported(Unsupported::Argument(47)))?;
            let value = match value {
                font::Value::Number(number) => number,
                font::Value::Name(text) => self.atoms.intern(text.as_bytes()).ok_or(Fail::Unsupported(Unsupported::Argument(47)))?.0,
            };
            properties.push((name, value));
        }
        let count = u16::clamped(properties.len());
        self.reply(client, 0, |mut out| {
            // 一番小さい寸法と一番大きい寸法 (LBEARING・RBEARING・幅・ASCENT・DESCENT・旗)。
            for bounds in [[0, 0, font::ADVANCE, -1, -10], [2, font::ADVANCE, font::ADVANCE, font::ASCENT, font::DESCENT]] {
                for value in bounds {
                    out = out.i16(i32::from(value));
                }
                out = out.zeros(6);
            }
            out = out.u16(0).u16(255).u16(0).u16(count).u8(0).u8(0).u8(0).u8(0).i16(i32::from(font::ASCENT)).i16(i32::from(font::DESCENT)).u32(256);
            for &(name, value) in &properties {
                out = out.u32(name).u32(value);
            }
            for character in font::CHARACTERS {
                let [left, right, ascent, descent, width] = character;
                for value in [left, right, width, ascent, descent] {
                    out = out.i16(i32::from(value));
                }
                out = out.zeros(2);
            }
            out
        });
        Ok(())
    }
}
