//! 色の表を作る・捨てる要求と、ウィンドウの色の表。
//!
//! 画面は深さ 24 の TrueColor の見た目一つで、表の中身は決まっている。表はウィンドウの属性に出る番号だけを持つ。

use super::id::WindowId;
use super::resource::Resource;
use super::window::mask;
use super::{COLORMAP, Client, Code, Fail, Server, VISUAL};
use crate::wire::Fields;

impl Server {
    pub(super) fn create_colormap(&mut self, client: Client, alloc: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let window = WindowId(fields.u32()?);
        let visual = fields.u32()?;
        fields.done()?;
        self.fresh(client, id)?;
        self.window(window)?;
        // AllocNone 0、AllocAll 1。色の決まった見た目には、全部の欄を確保できない。
        if alloc > 1 {
            return Err(Fail::Error(Code::Value, u32::from(alloc)));
        }
        if visual != VISUAL || alloc == 1 {
            return Err(Fail::Error(Code::Match, 0));
        }
        self.resources.insert(id, Resource::Colormap);
        Ok(())
    }

    pub(super) fn free_colormap(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        fields.done()?;
        // 画面の始めの表は捨てられない (Xorg は何もしないで受ける)。
        if id == COLORMAP {
            return Ok(());
        }
        if !self.resources.free(id, |resource| matches!(resource, Resource::Colormap)) {
            return Err(Fail::Error(Code::Colormap, id));
        }
        self.drop_colormap(id);
        Ok(())
    }

    /// 捨てた表 `id` を持つウィンドウは、表が無くなる。親と同じ表を持つウィンドウには知らせない (Xorg は親から順に表を外し、
    /// 親の表を共にするウィンドウは親の欄を読むので、その時にはもう表が合わない)。
    pub(super) fn drop_colormap(&mut self, id: u32) {
        let holds = |server: &Server, window: WindowId| server.windows.get(window).is_some_and(|found| found.colormap == id);
        let holders: Vec<(WindowId, bool)> = self
            .windows
            .subtree(super::ROOT)
            .into_iter()
            .filter(|&window| holds(self, window))
            .map(|window| (window, self.windows.get(window).and_then(|found| found.parent).is_some_and(|parent| holds(self, parent))))
            .collect();
        for (window, shared) in holders {
            if !shared {
                self.set_colormap(window, 0);
            } else if let Some(found) = self.windows.get_mut(window) {
                found.colormap = 0;
            }
        }
    }

    /// `window` の表を `colormap` (無ければ 0) にして、変わったら知らせる。
    pub(super) fn set_colormap(&mut self, window: WindowId, colormap: u32) {
        let Some(found) = self.windows.get_mut(window) else { return };
        if core::mem::replace(&mut found.colormap, colormap) == colormap {
            return;
        }
        // 画面に入っている表は、始めの表だけ。
        let installed = u8::from(colormap == COLORMAP);
        for client in self.listeners(window, mask::COLORMAP_CHANGE) {
            // ColormapNotify。
            self.event(client, 32, 0, |out| out.u32(window.0).u32(colormap).u8(1).u8(installed));
        }
    }

    /// 属性の値 `chosen` (0 は親から写す) の指す表。写せる表が無ければ `Match` の誤り。
    pub(super) fn colormap_of(&self, parent: Option<WindowId>, chosen: u32) -> Result<u32, Fail> {
        if chosen != 0 {
            return Ok(chosen);
        }
        let above = parent.and_then(|parent| self.windows.get(parent)).map(|parent| parent.colormap);
        above.filter(|&colormap| colormap != 0).ok_or(Fail::Error(Code::Match, 0))
    }
}
