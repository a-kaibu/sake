//! 画面に入っている色の表。画面は一つの表だけを入れる (Xorg の `mi/micmap.c`)。

use super::super::window::mask;
use super::super::{COLORMAP, Client, Fail, ROOT, Server};
use super::super::id::WindowId;
use crate::wire::Fields;

impl Server {
    /// `colormap` を持つウィンドウに、表が入ったか外れたかを知らせる。
    fn colormap_notices(&mut self, colormap: u32, installed: bool) {
        for window in self.windows.subtree(ROOT) {
            if self.windows.get(window).is_none_or(|found| found.colormap != colormap) {
                continue;
            }
            for client in self.listeners(window, mask::COLORMAP_CHANGE) {
                // ColormapNotify。
                self.event(client, 32, 0, |out| out.u32(window.0).u32(colormap).u8(0).u8(u8::from(installed)));
            }
        }
    }

    /// 入っている表を `colormap` にする。
    pub(super) fn install(&mut self, colormap: u32) {
        let old = self.colormaps.installed;
        if old == colormap {
            return;
        }
        self.colormap_notices(old, false);
        self.colormaps.installed = colormap;
        self.colormap_notices(colormap, true);
    }

    pub(in super::super) fn install_colormap(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        fields.done()?;
        self.colormap(colormap)?;
        self.install(colormap);
        Ok(())
    }

    /// 始めの表は外せない。ほかの表を外すと、始めの表が入る。
    pub(in super::super) fn uninstall_colormap(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let colormap = fields.u32()?;
        fields.done()?;
        self.colormap(colormap)?;
        if colormap != COLORMAP && colormap == self.colormaps.installed {
            self.install(COLORMAP);
        }
        Ok(())
    }

    pub(in super::super) fn list_installed_colormaps(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        fields.done()?;
        self.window(window)?;
        let installed = self.colormaps.installed;
        self.reply(client, 0, |out| out.u16(1).zeros(22).u32(installed));
        Ok(())
    }
}
