//! ウィンドウと入力の今の状態を聞く要求 (`GetWindowAttributes`・`QueryPointer`・`TranslateCoordinates`)。

use sake_geom::{Point, Rect};

use super::id::WindowId;
use super::window::EventMask;
use super::{Client, Fail, ROOT, Server, VISUAL};
use crate::wire::Fields;

impl Server {
    pub(super) fn get_window_attributes(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let window = self.window(id)?;
        let kept = window.kept;
        // 1 は InputOutput、2 は InputOnly。InputOnly は色の表を持たない。
        let class = if window.input_only { 2 } else { 1 };
        let colormap = window.colormap;
        // 0 は見せていない、1 は先祖が見せていない、2 は見えうる。
        let state = if !window.mapped { 0 } else if self.windows.viewable(id) { 2 } else { 1 };
        let redirect = u8::from(window.override_redirect);
        let all = window.selected.values().fold(EventMask::default(), |all, events| all.or(*events));
        let yours = window.selected.get(&client).copied().unwrap_or_default();
        let [low, high, ..] = window.do_not_propagate.0.to_le_bytes();
        let blocked = u16::from_le_bytes([low, high]);
        let installed = u8::from(colormap == self.colormaps.installed);
        self.reply(client, kept.backing_store, |out| {
            out.u32(VISUAL)
                .u16(class)
                .u8(kept.bit_gravity)
                .u8(kept.win_gravity)
                .u32(kept.backing_planes)
                .u32(kept.backing_pixel)
                .u8(kept.save_under)
                .u8(installed)
                .u8(state)
                .u8(redirect)
                .u32(colormap)
                .u32(all.0)
                .u32(yours.0)
                .u16(blocked)
                .zeros(2)
        });
        Ok(())
    }

    /// ポインタの位置と、その下にある `window` の子。入力は押して離すまでを一度に起こすので、要求の時には何も押していない。
    pub(super) fn query_pointer(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        let at = self.pointer.at;
        let origin = self.windows.origin(id);
        let child = self.child_towards(id, self.windows.at(at));
        self.reply(client, 1, |out| {
            out.u32(ROOT.0)
                .u32(WindowId::or_none(child))
                .i16(at.x)
                .i16(at.y)
                .i16(at.x.saturating_sub(origin.x))
                .i16(at.y.saturating_sub(origin.y))
                .u16(0)
        });
        Ok(())
    }

    /// 一つのウィンドウの中の座標を、他のウィンドウの中の座標にする。
    pub(super) fn translate_coordinates(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let source = WindowId(fields.u32()?);
        let destination = WindowId(fields.u32()?);
        let at = fields.point()?;
        fields.done()?;
        self.window(source)?;
        let window = self.window(destination)?;
        let from = self.windows.origin(source);
        let to = self.windows.origin(destination);
        let screen = Point { x: from.x.saturating_add(at.x), y: from.y.saturating_add(at.y) };
        // 縁を含めて点を持つ、見せた子のうち一番上。子は下から並ぶ。
        let mut child = None;
        for &below in &window.children {
            let holds = |rect: Rect<i32>| rect.left <= screen.x && screen.x < rect.right && rect.top <= screen.y && screen.y < rect.bottom;
            if self.windows.get(below).is_some_and(|window| window.mapped) && self.windows.outer(below).is_some_and(holds) {
                child = Some(below);
            }
        }
        self.reply(client, 1, |out| {
            out.u32(WindowId::or_none(child)).i16(screen.x.saturating_sub(to.x)).i16(screen.y.saturating_sub(to.y))
        });
        Ok(())
    }

    /// `parent` の子のうち、`descendant` かその先祖。
    pub(super) fn child_towards(&self, parent: WindowId, descendant: WindowId) -> Option<WindowId> {
        self.windows.lineage(descendant).windows(2).find_map(|pair| match *pair {
            [child, above] if above == parent => Some(child),
            _ => None,
        })
    }
}
