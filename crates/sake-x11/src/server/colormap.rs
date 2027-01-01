//! 色の表を作る・捨てる要求と、ウィンドウの色の表。
//!
//! 画面は深さ 24 の TrueColor の見た目一つで、表の中身は決まっている。表が持つのは、接続が確保した欄の数だけ。

pub(super) use self::cells::Cells;

use super::id::WindowId;
use super::resource::Resource;
use super::window::mask;
use super::{COLORMAP, Client, Code, Fail, Server, Unsupported, VISUAL};
use crate::wire::Fields;

mod cells;
mod installed;

/// 色の表の状態。
#[derive(Debug)]
pub(super) struct Colormaps {
    pub(super) installed: u32,
    pub(super) cells: Cells,
}

impl Default for Colormaps {
    fn default() -> Colormaps {
        Colormaps { installed: COLORMAP, cells: Cells::default() }
    }
}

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

    /// 色の表の番号を確かめる。
    pub(super) fn colormap(&self, id: u32) -> Result<(), Fail> {
        if id == COLORMAP || self.resources.is_colormap(id) { Ok(()) } else { Err(Fail::Error(Code::Colormap, id)) }
    }

    /// `AllocColor`。TrueColor なので、色の上位 8 ビットがそのまま画素になる。
    pub(super) fn alloc_color(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let asked = [fields.u16()?, fields.u16()?, fields.u16()?];
        fields.skip(2)?;
        fields.done()?;
        self.colormap(id)?;
        let [red, green, blue] = asked.map(|value| value.to_le_bytes()[1]);
        let pixel = u32::from_le_bytes([blue, green, red, 0]);
        self.colormaps.cells.take(id, client, pixel);
        let [red, green, blue] = channels(pixel);
        self.reply(client, 0, |out| out.u16(red).u16(green).u16(blue).zeros(2).u32(pixel).zeros(12));
        Ok(())
    }

    /// `QueryColors`。色の面の外のビットを持つ画素は `Value` の誤り。
    pub(super) fn query_colors(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let mut pixels = Vec::new();
        while fields.remaining() > 0 {
            pixels.push(fields.u32()?);
        }
        self.colormap(id)?;
        if let Some(&beyond) = pixels.iter().find(|&&pixel| pixel > 0x00FF_FFFF) {
            return Err(Fail::Error(Code::Value, beyond));
        }
        let count = u16::try_from(pixels.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(91)))?;
        self.reply(client, 0, |out| {
            pixels.iter().fold(out.u16(count).zeros(22), |out, &pixel| {
                let [red, green, blue] = channels(pixel);
                out.u16(red).u16(green).u16(blue).zeros(2)
            })
        });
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
        if self.colormaps.installed == id {
            self.install(COLORMAP);
        }
        self.colormaps.cells.drop_colormap(id);
        let mut holders = Vec::new();
        for window in self.windows.subtree(super::ROOT) {
            let Some(found) = self.windows.get(window) else { continue };
            if found.colormap != id {
                continue;
            }
            let above = found.parent.and_then(|parent| self.windows.get(parent));
            holders.push((window, above.is_some_and(|above| above.colormap == id)));
        }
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
        let installed = u8::from(colormap == self.colormaps.installed);
        for client in self.listeners(window, mask::COLORMAP_CHANGE) {
            // ColormapNotify。
            self.event(client, 32, 0, |out| out.u32(window.0).u32(colormap).u8(1).u8(installed));
        }
    }

    /// `CopyColormapAndFree`。新しい表を作り、この接続が元の表で確保した欄を移す。
    pub(super) fn copy_colormap_and_free(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let source = fields.u32()?;
        fields.done()?;
        self.fresh(client, id)?;
        self.colormap(source)?;
        self.resources.insert(id, Resource::Colormap);
        self.colormaps.cells.shift(client, [source, id]);
        Ok(())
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

/// 画素の赤・緑・青を 16 ビットに広げた値 (8 ビットを二つ並べる)。
pub(super) const fn channels(pixel: u32) -> [u16; 3] {
    let [blue, green, red, _] = pixel.to_le_bytes();
    [u16::from_le_bytes([red, red]), u16::from_le_bytes([green, green]), u16::from_le_bytes([blue, blue])]
}
