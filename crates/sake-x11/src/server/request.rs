//! 要求の読み取りと実行 (X11 の中核の要求)。

use crate::keyboard::{FIRST, MODIFIERS, PER_KEY, PER_MODIFIER, symbols};
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_geom::Rect;
use sake_ordered::BTreeMap as Map;

use super::id::{ContextId, FontId, WindowId};
use super::property::{Format, Property};
use super::window::{EventMask, Window, mask};
use super::{COLORMAP, Client, Code, Context, Fail, Font, ROOT, Server, Unsupported, VISUAL};
use crate::atom::Atom;
use crate::font;
use crate::wire::{Fields, pad};

/// 要求の始めの欄。
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    pub(super) opcode: u8,
    /// 2 バイト目。
    pub(super) data: u8,
}

/// 旗 `mask` の立っている順の番号と値。値は旗ごとに 4 バイト。
fn values(fields: &mut Fields<'_>, mask: u32, known: u32) -> Result<Vec<(u32, u32)>, Fail> {
    // Xorg は、値の数を旗の数と比べてから、知らない旗を調べる。
    if fields.remaining() != sake_num::host_len(mask.count_ones()).saturating_mul(4) {
        return Err(Fail::Error(Code::Length, 0));
    }
    if mask & !known != 0 {
        return Err(Fail::Error(Code::Value, mask));
    }
    let mut found = Vec::new();
    for bit in (0..32_u32).filter(|bit| mask & 1_u32.wrapping_shl(*bit) != 0) {
        found.push((bit, fields.u32()?));
    }
    Ok(found)
}

/// `value` が `limit` 以下であることを確かめる。
const fn at_most(value: u32, limit: u32) -> Result<(), Fail> {
    if value <= limit { Ok(()) } else { Err(Fail::Error(Code::Value, value)) }
}

/// ウィンドウの属性の旗の全部 (15 個)。
const ATTRIBUTES: u32 = 0x7FFF;
/// `InputOnly` のウィンドウが持てる属性 (win-gravity・override-redirect・event-mask・do-not-propagate・cursor)。
const INPUT_ONLY_ATTRIBUTES: u32 = 0x5A20;
/// GC の属性の旗の全部 (23 個)。
const COMPONENTS: u32 = 0x007F_FFFF;

/// 属性の値を確かめて、ウィンドウに残すもの。
#[derive(Clone, Copy, Debug, Default)]
struct Attributes {
    events: Option<EventMask>,
    do_not_propagate: Option<EventMask>,
    override_redirect: Option<bool>,
}

fn attributes(list: &[(u32, u32)], opcode: u8) -> Result<Attributes, Fail> {
    let mut found = Attributes::default();
    for &(bit, value) in list {
        match bit {
            // background-pixmap・border-pixmap: None (0) と ParentRelative・CopyFromParent (1) のほかは、画素の表の番号。
            0 | 2 if value > 1 => return Err(Fail::Error(Code::Pixmap, value)),
            4 | 5 => at_most(value, 10)?,
            6 => at_most(value, 2)?,
            9 => {
                at_most(value, 1)?;
                found.override_redirect = Some(value == 1);
            }
            10 => at_most(value, 1)?,
            11 => {
                let events = EventMask(value);
                if !events.within(mask::ALL) {
                    return Err(Fail::Error(Code::Value, value));
                }
                // ウィンドウマネージャの横取りと、VisibilityNotify と KeymapNotify は扱わない。
                if events.intersects(mask::RESIZE_REDIRECT.or(mask::SUBSTRUCTURE_REDIRECT).or(mask::KEYMAP).or(mask::VISIBILITY)) {
                    return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
                }
                found.events = Some(events);
            }
            12 => {
                if !EventMask(value).within(mask::PROPAGATABLE) {
                    return Err(Fail::Error(Code::Value, value));
                }
                found.do_not_propagate = Some(EventMask(value));
            }
            13 if value != 0 && value != COLORMAP => return Err(Fail::Error(Code::Colormap, value)),
            14 if value != 0 => return Err(Fail::Error(Code::Cursor, value)),
            _ => {}
        }
    }
    Ok(found)
}

impl Server {
    pub(super) fn request(&mut self, client: Client, head: Head, mut fields: Fields<'_>) -> Result<(), Fail> {
        let fields = &mut fields;
        match head.opcode {
            1 => self.create_window(client, head.data, fields),
            2 => self.change_window_attributes(client, fields),
            4 => self.destroy_window(fields),
            8 => self.map_window(fields),
            10 => self.unmap_window(fields),
            14 => self.get_geometry(client, fields),
            15 => self.query_tree(client, fields),
            16 => self.intern_atom(client, head.data, fields),
            17 => self.get_atom_name(client, fields),
            18 => self.change_property(head.data, fields),
            19 => self.delete_property(fields),
            20 => self.get_property(client, head.data, fields),
            43 => {
                fields.done()?;
                // Xorg の始めの入力の焦点は PointerRoot (1) で、戻し先は None (0)。
                self.reply(client, 0, |out| out.u32(1));
                Ok(())
            }
            45 => self.open_font(client, fields),
            46 => {
                let font = FontId(fields.u32()?);
                fields.done()?;
                self.fonts.remove(&font).map(|Font| ()).ok_or(Fail::Error(Code::Font, font.0))
            }
            47 => self.query_font(client, fields),
            55 => self.create_context(client, fields),
            56 => self.change_context(fields),
            60 => {
                let context = ContextId(fields.u32()?);
                fields.done()?;
                self.contexts.remove(&context).map(|_| ()).ok_or(Fail::Error(Code::GContext, context.0))
            }
            61 => self.clear_area(head.data, fields),
            70 => self.fill_rectangles(fields),
            74 => self.poly_text(fields),
            76 => self.image_text(head.data, fields),
            98 => {
                let length = usize::from(fields.u16()?);
                fields.skip(2)?;
                fields.skip(length)?;
                fields.end()?;
                // 拡張は一つも無い。
                self.reply(client, 0, |out| out.u32(0));
                Ok(())
            }
            101 => self.get_keyboard_mapping(client, fields),
            119 => {
                fields.done()?;
                self.reply(client, PER_MODIFIER, |out| out.zeros(24).raw(&MODIFIERS));
                Ok(())
            }
            127 => Ok(()),
            // 中核の要求の番号は 1 から 119 と 127。
            3 | 5..=7 | 9 | 11..=13 | 21..=42 | 44 | 48..=54 | 57..=59 | 62..=69 | 71..=73 | 75 | 77..=97 | 99..=100 | 102..=118 => Err(Fail::Unsupported(Unsupported::Request(head.opcode))),
            0 | 120..=126 | 128..=u8::MAX => Err(Fail::Error(Code::Request, 0)),
        }
    }

    fn get_keyboard_mapping(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let first = fields.u8()?;
        let count = fields.u8()?;
        fields.skip(2)?;
        fields.done()?;
        if first < FIRST {
            return Err(Fail::Error(Code::Value, u32::from(first)));
        }
        if u16::from(first).saturating_add(u16::from(count)) > 256 {
            return Err(Fail::Error(Code::Value, u32::from(count)));
        }
        let codes = (0..count).map(|at| first.saturating_add(at));
        self.reply(client, PER_KEY, |mut out| {
            out = out.zeros(24);
            for code in codes {
                for symbol in symbols(code) {
                    out = out.u32(symbol);
                }
            }
            out
        });
        Ok(())
    }

    fn create_window(&mut self, client: Client, depth: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let parent = WindowId(fields.u32()?);
        let at = fields.point()?;
        let size = fields.size()?;
        let border = i32::from(fields.u16()?);
        let class = fields.u16()?;
        let visual = fields.u32()?;
        let chosen = fields.u32()?;
        let list = values(fields, chosen, ATTRIBUTES)?;
        self.fresh(client, id.0)?;
        let above = self.window(parent)?;
        let (above_input_only, above_depth) = (above.input_only, above.depth);
        if size.width == 0 || size.height == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        let input_only = match class {
            0 => above_input_only,
            1 => false,
            2 => true,
            _ => return Err(Fail::Error(Code::Value, u32::from(class))),
        };
        let mismatch = Fail::Error(Code::Match, 0);
        if input_only {
            if border != 0 || depth != 0 || chosen & !INPUT_ONLY_ATTRIBUTES != 0 {
                return Err(mismatch);
            }
        } else if above_input_only || (depth != 0 && depth != 24) || (depth == 0 && above_depth != 24) {
            return Err(mismatch);
        }
        if visual != 0 && visual != VISUAL {
            return Err(mismatch);
        }
        let found = attributes(&list, 1)?;
        let mut selected = Map::new();
        if let Some(events) = found.events.filter(|events| !events.is_empty()) {
            selected.insert(client, events);
        }
        let window = Window {
            parent: Some(parent),
            children: Vec::new(),
            at,
            size,
            border,
            input_only,
            depth: if input_only { 0 } else { 24 },
            mapped: false,
            override_redirect: found.override_redirect == Some(true),
            selected,
            do_not_propagate: found.do_not_propagate.absent(Absent::Omitted, EventMask::default()),
            properties: Map::new(),
            written: Vec::new(),
        };
        let redirect = window.override_redirect;
        self.windows.insert(id, window);
        for to in self.listeners(parent, mask::SUBSTRUCTURE) {
            self.event(to, 16, 0, |out| {
                out.u32(parent.0).u32(id.0).i16(at.x).i16(at.y).i16(size.width).i16(size.height).i16(border).u8(u8::from(redirect))
            });
        }
        Ok(())
    }

    pub(super) fn listeners(&self, window: WindowId, events: EventMask) -> Vec<Client> {
        self.windows.get(window).map(|window| window.listeners(events)).absent_default(Absent::NotFound)
    }

    /// `window` の構造の出来事を、自分の `StructureNotify` と親の `SubstructureNotify` に送る。`body` は window の後ろの欄。
    fn structure(&mut self, window: WindowId, code: u8, tail: &[u8]) {
        let parent = self.windows.get(window).and_then(|window| window.parent);
        let own = self.listeners(window, mask::STRUCTURE).into_iter().map(|client| (client, window));
        let above = parent.into_iter().flat_map(|parent| self.listeners(parent, mask::SUBSTRUCTURE).into_iter().map(move |client| (client, parent)));
        let listeners: Vec<(Client, WindowId)> = own.chain(above).collect();
        for (client, event) in listeners {
            self.event(client, code, 0, |out| out.u32(event.0).u32(window.0).raw(tail));
        }
    }

    fn change_window_attributes(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let chosen = fields.u32()?;
        let list = values(fields, chosen, ATTRIBUTES)?;
        let window = self.window(id)?;
        if window.input_only && chosen & !INPUT_ONLY_ATTRIBUTES != 0 {
            return Err(Fail::Error(Code::Match, 0));
        }
        let found = attributes(&list, 2)?;
        if let Some(events) = found.events {
            let taken = window.selected.iter().any(|(other, selected)| *other != client && selected.and(events).intersects(mask::EXCLUSIVE));
            if taken {
                return Err(Fail::Error(Code::Access, 0));
            }
        }
        let Some(window) = self.windows.get_mut(id) else { return Ok(()) };
        match found.events {
            Some(events) if events.is_empty() => {
                window.selected.remove(&client);
            }
            Some(events) => {
                window.selected.insert(client, events);
            }
            None => {}
        }
        if let Some(mask) = found.do_not_propagate {
            window.do_not_propagate = mask;
        }
        if let Some(redirect) = found.override_redirect {
            window.override_redirect = redirect;
        }
        Ok(())
    }

    fn map_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let window = self.window(id)?;
        if window.mapped {
            return Ok(());
        }
        let redirect = u8::from(window.override_redirect);
        self.repaint(|server| {
            if let Some(window) = server.windows.get_mut(id) {
                window.mapped = true;
            }
            server.structure(id, 19, &[redirect]);
        });
        Ok(())
    }

    fn unmap(&mut self, id: WindowId) {
        if id == ROOT || self.windows.get(id).is_none_or(|window| !window.mapped) {
            return;
        }
        self.repaint(|server| {
            server.structure(id, 18, &[0]);
            if let Some(window) = server.windows.get_mut(id) {
                window.mapped = false;
            }
        });
    }

    fn unmap_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.unmap(id);
        Ok(())
    }

    /// `id` とその子孫を捨てる。子孫の `DestroyNotify` を先に送る。
    pub(super) fn destroy(&mut self, id: WindowId) {
        if id == ROOT || self.windows.get(id).is_none() {
            return;
        }
        self.unmap(id);
        for gone in self.windows.leaves_first(id) {
            self.structure(gone, 17, &[]);
        }
        self.windows.remove(id);
    }

    fn destroy_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.destroy(id);
        Ok(())
    }

    fn get_geometry(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let window = self.windows.get(id).ok_or(Fail::Error(Code::Drawable, id.0))?;
        let (depth, at, size, border) = (window.depth, window.at, window.size, window.border);
        self.reply(client, depth, |out| out.u32(ROOT.0).i16(at.x).i16(at.y).i16(size.width).i16(size.height).i16(border));
        Ok(())
    }

    fn query_tree(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let window = self.window(id)?;
        let parent = WindowId::or_none(window.parent);
        let children = window.children.clone();
        let count = u16::try_from(children.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(15)))?;
        self.reply(client, 0, |out| children.iter().fold(out.u32(ROOT.0).u32(parent).u16(count).zeros(14), |out, child| out.u32(child.0)));
        Ok(())
    }

    fn intern_atom(&mut self, client: Client, only_if_exists: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let name = fields.bytes(length)?;
        fields.end()?;
        at_most(u32::from(only_if_exists), 1)?;
        let atom = if only_if_exists == 1 {
            self.atoms.find(name).absent(Absent::NotFound, Atom(0))
        } else {
            self.atoms.intern(name).ok_or(Fail::Unsupported(Unsupported::Argument(16)))?
        };
        self.reply(client, 0, |out| out.u32(atom.0));
        Ok(())
    }

    fn atom(&self, atom: Atom) -> Result<&[u8], Fail> {
        self.atoms.name(atom).ok_or(Fail::Error(Code::Atom, atom.0))
    }

    fn get_atom_name(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let atom = Atom(fields.u32()?);
        fields.done()?;
        let name = self.atom(atom)?.to_vec();
        let length = u16::try_from(name.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(17)))?;
        self.reply(client, 0, |out| out.u16(length).zeros(22).raw(&name));
        Ok(())
    }

    fn property_notify(&mut self, window: WindowId, atom: Atom, deleted: bool) {
        let time = self.time;
        for client in self.listeners(window, mask::PROPERTY) {
            self.event(client, 28, 0, |out| out.u32(window.0).u32(atom.0).u32(time).u8(u8::from(deleted)));
        }
    }

    fn change_property(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        let kind = Atom(fields.u32()?);
        let bits = fields.u8()?;
        fields.skip(3)?;
        let count = sake_num::host_len(fields.u32()?);
        at_most(u32::from(mode), 2)?;
        let format = Format::new(bits).ok_or(Fail::Error(Code::Value, u32::from(bits)))?;
        let length = count.checked_mul(format.size()).ok_or(Fail::Error(Code::Length, 0))?;
        let data = format.reorder(fields.order(), fields.bytes(length)?);
        if fields.remaining() != pad(length) {
            return Err(Fail::Error(Code::Length, 0));
        }
        self.window(id)?;
        self.atom(property)?;
        self.atom(kind)?;
        let Some(window) = self.windows.get_mut(id) else { return Ok(()) };
        let next = match (window.properties.get(&property), mode) {
            (None, _) | (Some(_), 0) => Property { kind, format, data },
            (Some(old), _) => {
                if old.kind != kind || old.format != format {
                    return Err(Fail::Error(Code::Match, 0));
                }
                let joined = if mode == 1 { [data, old.data.clone()].concat() } else { [old.data.clone(), data].concat() };
                Property { kind, format, data: joined }
            }
        };
        window.properties.insert(property, next);
        self.property_notify(id, property, false);
        Ok(())
    }

    fn delete_property(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.atom(property)?;
        let removed = self.windows.get_mut(id).and_then(|window| window.properties.remove(&property)).is_some();
        if removed {
            self.property_notify(id, property, true);
        }
        Ok(())
    }

    fn get_property(&mut self, client: Client, delete: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        // 0 は AnyPropertyType。
        let wanted = fields.u32()?;
        let wanted = (wanted != 0).then_some(Atom(wanted));
        let offset = fields.u32()?;
        let longs = fields.u32()?;
        fields.done()?;
        at_most(u32::from(delete), 1)?;
        let window = self.window(id)?;
        self.atom(property)?;
        if let Some(wanted) = wanted {
            self.atom(wanted)?;
        }
        let Some(found) = window.properties.get(&property) else {
            self.reply(client, 0, |out| out.u32(0).u32(0).u32(0));
            return Ok(());
        };
        let (kind, format, total) = (found.kind, found.format, found.data.len());
        if wanted.is_some_and(|wanted| wanted != kind) {
            let total = sake_num::len32(total).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
            self.reply(client, format.bits(), |out| out.u32(kind.0).u32(total).u32(0));
            return Ok(());
        }
        let start = sake_num::host_len(offset).checked_mul(4).filter(|start| *start <= total).ok_or(Fail::Error(Code::Value, offset))?;
        let length = sake_num::host_len(longs).saturating_mul(4).min(total.saturating_sub(start));
        let after = total.saturating_sub(start).saturating_sub(length);
        let value = found.data.get(start..).and_then(|rest| rest.get(..length)).ok_or(Fail::Error(Code::Value, offset))?;
        let value = format.reorder(fields.order(), value);
        let after32 = sake_num::len32(after).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
        let units = sake_num::len32(length.checked_div(format.size()).absent(Absent::DividedByZero, 0)).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
        let deleted = delete == 1 && after == 0;
        // Xorg は、消すことを知らせてから返事を送る。
        if deleted {
            self.property_notify(id, property, true);
        }
        self.reply(client, format.bits(), |out| out.u32(kind.0).u32(after32).u32(units).zeros(12).raw(&value));
        if deleted && let Some(window) = self.windows.get_mut(id) {
            window.properties.remove(&property);
        }
        Ok(())
    }

    fn open_font(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let name = fields.bytes(length)?;
        fields.end()?;
        self.fresh(client, id)?;
        if !(name.eq_ignore_ascii_case(b"fixed") || name.eq_ignore_ascii_case(b"6x13")) {
            return Err(Fail::Error(Code::Name, 0));
        }
        self.fonts.insert(FontId(id), Font);
        Ok(())
    }

    /// 字形か、字形を持つ GC の寸法を返す。扱う字形は一つなので、どれも同じ返事になる。
    fn query_font(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        fields.done()?;
        if !self.fonts.contains_key(&FontId(id)) && !self.contexts.contains_key(&ContextId(id)) {
            return Err(Fail::Error(Code::Font, id));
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

    /// GC の属性の値を `context` に書く。
    fn components(&self, mut context: Context, list: &[(u32, u32)], opcode: u8) -> Result<Context, Fail> {
        let beyond = Fail::Unsupported(Unsupported::Argument(opcode));
        for &(bit, value) in list {
            match bit {
                // function: GXcopy (3) のほかは、下の画素と混ぜるので、文字が見えるかが分からない。
                0 => {
                    at_most(value, 15)?;
                    if value != 3 {
                        return Err(beyond);
                    }
                }
                // line-style と join-style は 0 から 2、cap-style と fill-style は 0 から 3。
                5 | 7 => at_most(value, 2)?,
                6 | 8 => at_most(value, 3)?,
                // fill-rule・graphics-exposures・arc-mode は二つに一つ。
                9 | 16 | 22 => at_most(value, 1)?,
                10 | 11 => return Err(Fail::Error(Code::Pixmap, value)),
                14 => {
                    let font = FontId(value);
                    if !self.fonts.contains_key(&font) {
                        return Err(Fail::Error(Code::Font, value));
                    }
                    context.font = Some(font);
                }
                // subwindow-mode: IncludeInferiors (1) は子の上にも描く。
                15 => {
                    at_most(value, 1)?;
                    if value != 0 {
                        return Err(beyond);
                    }
                }
                // clip-x-origin・clip-y-origin は clip-mask と一緒にだけ効く。
                19 if value != 0 => return Err(Fail::Error(Code::Pixmap, value)),
                21 if value == 0 => return Err(Fail::Error(Code::Value, 0)),
                _ => {}
            }
        }
        Ok(context)
    }

    fn create_context(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let drawable = WindowId(fields.u32()?);
        let chosen = fields.u32()?;
        let list = values(fields, chosen, COMPONENTS)?;
        self.fresh(client, id)?;
        self.paintable(drawable)?;
        let context = self.components(Context { font: None }, &list, 55)?;
        self.contexts.insert(ContextId(id), context);
        Ok(())
    }

    fn change_context(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = ContextId(fields.u32()?);
        let chosen = fields.u32()?;
        let list = values(fields, chosen, COMPONENTS)?;
        let context = self.contexts.get(&id).copied().ok_or(Fail::Error(Code::GContext, id.0))?;
        let context = self.components(context, &list, 56)?;
        self.contexts.insert(id, context);
        Ok(())
    }

    fn clear_area(&mut self, exposures: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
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
        self.cover(id, area);
        if exposures == 1 {
            let local = self.local(id, &self.seen(id, area));
            self.expose_events(id, &local);
        }
        Ok(())
    }

    fn fill_rectangles(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = WindowId(fields.u32()?);
        let context = ContextId(fields.u32()?);
        let mut areas = Vec::new();
        while fields.remaining() > 0 {
            let at = fields.point()?;
            let size = fields.size()?;
            areas.push(Rect { left: at.x, top: at.y, right: at.x.saturating_add(size.width), bottom: at.y.saturating_add(size.height) });
        }
        self.drawable(drawable, context)?;
        for area in areas {
            self.cover(drawable, area);
        }
        Ok(())
    }

    fn image_text(&mut self, length: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = WindowId(fields.u32()?);
        let context = ContextId(fields.u32()?);
        let at = fields.point()?;
        let text = fields.bytes(usize::from(length))?;
        fields.end()?;
        self.drawable(drawable, context)?;
        // ImageText は字の囲みを背景の色で塗ってから書く。
        self.cover(drawable, super::draw::area(at, text));
        self.write(drawable, at, text);
        Ok(())
    }

    fn poly_text(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let drawable = WindowId(fields.u32()?);
        let context = ContextId(fields.u32()?);
        let mut at = fields.point()?;
        self.drawable(drawable, context)?;
        // 残りが 1 バイトなら詰め物。
        while fields.remaining() >= 2 {
            let length = fields.u8()?;
            if length == u8::MAX {
                // 字形の切り替え。番号はいつも上位のバイトから。
                let font = FontId(u32::from_be_bytes(fields.array()?));
                if !self.fonts.contains_key(&font) {
                    return Err(Fail::Error(Code::Font, font.0));
                }
                if let Some(context) = self.contexts.get_mut(&context) {
                    context.font = Some(font);
                }
                continue;
            }
            let delta = i8::from_ne_bytes([fields.u8()?]);
            let text = fields.bytes(usize::from(length))?;
            at.x = at.x.saturating_add(i32::from(delta));
            self.write(drawable, at, text);
            at.x = at.x.saturating_add(super::draw::area(at, text).right.saturating_sub(at.x));
        }
        Ok(())
    }
}
