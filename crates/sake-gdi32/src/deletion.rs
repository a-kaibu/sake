//! 選んだまま消したオブジェクトの終わり (消すときの答えは [`sake_gdi32_core::objects`])。

#[cfg(test)]
mod tests;

use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake_gdi32_core::display::Display;
use sake_gdi32_core::freeing::{self, dc::{Deleting, Devices}};
use sake_gdi32_core::metafile::Format;
use sake_gdi32_core::objects::{self, Deletion, Standing};
use sake_gdi32_core::objects::Table as _;
use super::{Bitmap, Gdi, Hgdi, Object};
use crate::cases::Gdi32Case;

/// 消す・戻す関数の借りる表。
pub(crate) fn freeing<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut (dyn freeing::Table + 'static) {
    ctx.dll_mut()
}

/// DeleteDC の借りる状態。
pub(crate) fn deleting<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Deleting<'a> {
    let (gdi, core, _) = ctx.parts();
    Deleting { table: gdi, recording: &mut core.recording_dcs }
}

impl Devices for Gdi {
    fn recording_format(&self, dc: Hgdi) -> Option<Format> {
        crate::metafile::recording_format(self, dc.0)
    }

    fn abandon_metafile(&mut self, dc: Hgdi) {
        self.meta_files.remove(&dc);
        self.remove(dc);
        self.abandoned_dcs.insert(dc);
    }

    fn display_of(&self, dc: Hgdi) -> Option<Display> {
        self.display(dc)
    }

    fn delete_display(&mut self, dc: Hgdi) {
        self.delete_display(dc);
    }

    fn retire_dc(&mut self, dc: Hgdi) {
        self.retire_dc(dc);
    }
}

impl freeing::Table for Gdi {
    fn deletion(&self, handle: Hgdi) -> Deletion {
        self.deletion(handle)
    }

    fn keep_deleted(&mut self, handle: Hgdi) {
        self.keep_deleted(handle);
    }

    fn doom(&mut self, handle: Hgdi) {
        self.doom(handle);
    }

    fn discard(&mut self, handle: Hgdi) -> Option<Va> {
        match self.remove(handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(dib.bits),
            _ => None,
        }
    }

    fn holds_bitmap(&self, dc: Hgdi) -> Option<bool> {
        self.dc_ref(dc).map(|state| state.bitmap().is_some())
    }

    fn is_dead_dc(&self, dc: Hgdi) -> bool {
        self.is_dead_dc(dc)
    }

    fn save_dc(&mut self, dc: Hgdi) -> Option<u32> {
        self.save_dc(dc)
    }

    fn restore_dc(&mut self, dc: Hgdi, level: i32) -> Option<bool> {
        self.restore_dc(dc, level)
    }

    fn orphans(&mut self) -> Vec<Va> {
        self.orphans()
    }
}

impl Gdi {
    /// ハンドル `handle` を消すときにすること。
    ///
    /// # 契約
    /// - 後: 表のオブジェクトと、標準か、DC に選んであるかの [`objects::deletion`] @test(sake::guests fontselect::the_default_host_matches_windows)
    pub(super) fn deletion(&self, handle: Hgdi) -> Deletion {
        let in_use = self.in_use(handle) || self.palette_in_use(handle) || self.color_space_in_use(handle);
        match objects::deletion(self.kind(handle), Standing { stock: self.is_stock(handle), in_use }) {
            Deletion::Destroy if self.meta_files.contains_key(&handle) => Deletion::Refuse(Gdi32Case::MetafileDeletedAsObject),
            chosen @ (Deletion::Destroy | Deletion::Untouched | Deletion::Missing | Deletion::Keep | Deletion::Doom | Deletion::Remove | Deletion::Refuse(_)) => chosen,
        }
    }

    /// SelectObject で DC に選んだもの (ペン・ブラシ・フォント・ビットマップ) か。SaveDC で積んだ状態も見る。
    pub(super) fn in_use(&self, handle: Hgdi) -> bool {
        self.pen_in_use(handle) || self.brush_in_use(handle) || self.selected(handle, |state| state.font.handle()) || self.owner(handle).is_some()
    }

    /// DC に選んだままの `handle` を消したことにする。
    ///
    /// # 契約
    /// - 後: 選んでいる DC が無くなると消える @test(random_calls_follow_the_model)
    pub(super) fn doom(&mut self, handle: Hgdi) {
        self.doomed.insert(handle);
    }

    /// 選んだまま消したものか。
    pub(super) fn is_doomed(&self, handle: Hgdi) -> bool {
        self.doomed.contains(&handle)
    }

    /// 選んだまま消したもののうち、もう選んでいる DC の無いもの。
    fn unselected(&self) -> Vec<Hgdi> {
        let mut free = Vec::new();
        for handle in &self.doomed {
            if !self.in_use(*handle) {
                free.push(*handle);
            }
        }
        free
    }

    /// 選んだまま消したペンとブラシのうち、選んでいる DC が無くなったものを消す。ビットマップは画素のメモリも返すので [`Gdi::orphans`] で消す。
    ///
    /// # 契約
    /// - 後: 選んでいる DC の無い、消したペンとブラシが残らない @test(random_calls_follow_the_model)
    pub(super) fn bury(&mut self) {
        for handle in self.unselected() {
            if !matches!(self.get(handle), Some(Object::Bitmap(..))) {
                self.remove(handle);
            }
        }
    }

    /// 選んだまま消したもののうち、選んでいる DC が無くなったものを全て消し、呼び手が返す DIB の画素のメモリを渡す。
    ///
    /// # 契約
    /// - 後: 選んでいる DC の無い、消したものが残らない @test(random_calls_follow_the_model)
    #[must_use]
    pub(super) fn orphans(&mut self) -> Vec<Va> {
        let mut bits = Vec::new();
        for handle in self.unselected() {
            if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = self.remove(handle) {
                bits.push(dib.bits);
            }
        }
        bits
    }
}
