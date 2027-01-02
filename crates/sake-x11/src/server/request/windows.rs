//! ウィンドウを作る・変える・出し入れする・捨てる要求と、木を聞く要求。

use crate::server::screen::Background;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use crate::server::{Client, Code, Fail, ROOT, Server, Unsupported, VISUAL};
use crate::server::id::{PixmapId, WindowId};
use crate::server::property::Properties;
use crate::server::window::{EventMask, Kept, Window, mask};
use crate::wire::{Fields, Writer};
use super::values;
use super::attributes::{ATTRIBUTES, INPUT_ONLY_ATTRIBUTES, attributes};
use sake_ordered::BTreeMap as Map;

impl Server {
    pub(super) fn create_window(&mut self, client: Client, depth: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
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
        let found = attributes(&self.resources, &list, 1)?;
        let colormap = if input_only { 0 } else { self.colormap_of(Some(parent), found.colormap.absent(Absent::Omitted, 0))? };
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
            kept: found.kept.iter().fold(Kept::default(), |kept, keep| keep.apply(kept)),
            background: found.background.absent(Absent::Omitted, Background::None),
            colormap,
            selected,
            xinput: crate::server::xinput::Selections::default(),
            do_not_propagate: found.do_not_propagate.absent(Absent::Omitted, EventMask::default()),
            properties: Properties::default(),
            written: Vec::new(),
            visibility: None,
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

    pub(in crate::server) fn listeners(&self, window: WindowId, events: EventMask) -> Vec<Client> {
        self.windows.get(window).map(|window| window.listeners(events)).absent_default(Absent::NotFound)
    }

    /// `window` の構造の出来事を、自分の `StructureNotify` と親の `SubstructureNotify` に送る。`body` は window の後ろの欄。
    pub(in crate::server) fn structure(&mut self, window: WindowId, code: u8, tail: &[u8]) {
        self.announce(window, code, |out| out.raw(tail));
    }

    /// [`Server::structure`] と同じ宛先に、window の後ろの欄を `body` で書いて送る。
    pub(in crate::server) fn announce(&mut self, window: WindowId, code: u8, body: impl Fn(Writer) -> Writer) {
        let parent = self.windows.get(window).and_then(|window| window.parent);
        let own = self.listeners(window, mask::STRUCTURE).into_iter().map(|client| (client, window));
        let above = parent.into_iter().flat_map(|parent| self.listeners(parent, mask::SUBSTRUCTURE).into_iter().map(move |client| (client, parent)));
        let listeners: Vec<(Client, WindowId)> = own.chain(above).collect();
        for (client, event) in listeners {
            self.event(client, code, 0, |out| body(out.u32(event.0).u32(window.0)));
        }
    }

    pub(super) fn change_window_attributes(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let chosen = fields.u32()?;
        let list = values(fields, chosen, ATTRIBUTES)?;
        let window = self.window(id)?;
        if window.input_only && chosen & !INPUT_ONLY_ATTRIBUTES != 0 {
            return Err(Fail::Error(Code::Match, 0));
        }
        let found = attributes(&self.resources, &list, 2)?;
        if let Some(events) = found.events {
            let taken = window.selected.iter().any(|(other, selected)| *other != client && selected.and(events).intersects(mask::EXCLUSIVE));
            if taken {
                return Err(Fail::Error(Code::Access, 0));
            }
        }
        let colormap = match found.colormap {
            Some(chosen) => Some(self.colormap_of(window.parent, chosen)?),
            None => None,
        };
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
        window.kept = found.kept.iter().fold(window.kept, |kept, keep| keep.apply(kept));
        if let Some(background) = found.background {
            window.background = background;
        }
        if let Some(colormap) = colormap {
            self.set_colormap(id, colormap);
        }
        Ok(())
    }

    pub(super) fn map_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        if !self.window(id)?.mapped {
            self.map(id);
        }
        Ok(())
    }

    /// 出ていないウィンドウを出して知らせる。
    pub(super) fn map(&mut self, id: WindowId) {
        let redirect = u8::from(self.windows.get(id).is_some_and(|window| window.override_redirect));
        self.repaint(|server| {
            if let Some(window) = server.windows.get_mut(id) {
                window.mapped = true;
            }
            server.structure(id, 19, &[redirect]);
        });
    }

    pub(super) fn map_subwindows(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let mut hidden = Vec::new();
        // Xorg は上の子から順に map する。
        for &child in self.window(id)?.children.iter().rev() {
            if let Some(window) = self.windows.get(child)
                && !window.mapped
            {
                hidden.push((child, u8::from(window.override_redirect)));
            }
        }
        self.repaint(|server| {
            for (child, redirect) in hidden {
                if let Some(window) = server.windows.get_mut(child) {
                    window.mapped = true;
                }
                server.structure(child, 19, &[redirect]);
            }
        });
        Ok(())
    }

    pub(super) fn unmap(&mut self, id: WindowId) {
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

    pub(super) fn unmap_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.unmap(id);
        Ok(())
    }

    /// `id` とその子孫を捨てる。子孫の `DestroyNotify` を先に送る。
    pub(in crate::server) fn destroy(&mut self, id: WindowId) {
        if id == ROOT || self.windows.get(id).is_none() {
            return;
        }
        self.unmap(id);
        for gone in self.windows.leaves_first(id) {
            self.structure(gone, 17, &[]);
            self.selections.drop_window(gone);
            self.drop_passive_of_window(gone);
        }
        self.windows.remove(id);
    }

    pub(super) fn destroy_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.destroy(id);
        Ok(())
    }

    pub(super) fn get_geometry(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let (depth, at, size, border) = if let Some(window) = self.windows.get(id) {
            (window.depth, window.at, window.size, window.border)
        } else {
            let pixmap = self.resources.pixmap(PixmapId(id.0)).ok_or(Fail::Error(Code::Drawable, id.0))?;
            (pixmap.depth, Point { x: 0, y: 0 }, Size { width: i32::from(pixmap.size.width), height: i32::from(pixmap.size.height) }, 0)
        };
        self.reply(client, depth, |out| out.u32(ROOT.0).i16(at.x).i16(at.y).i16(size.width).i16(size.height).i16(border));
        Ok(())
    }

    pub(super) fn query_tree(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let window = self.window(id)?;
        let parent = WindowId::or_none(window.parent);
        let children = window.children.clone();
        let count = u16::try_from(children.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(15)))?;
        self.reply(client, 0, |out| children.iter().fold(out.u32(ROOT.0).u32(parent).u16(count).zeros(14), |out, child| out.u32(child.0)));
        Ok(())
    }
}
