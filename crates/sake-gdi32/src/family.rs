//! 消したオブジェクトへの答えを、番号の種類 ([`sake_gdi32_core::family`]) から決める。

use sake_gdi32_core::family::Family;
use super::{Gdi, Hgdi, Life, Object};

/// オブジェクト `object` の種類。
///
/// # 契約
/// - 後: オブジェクトの種類 @test(sake::guests gdigone::the_default_host_matches_windows)
pub(super) const fn family_of(object: &Object) -> Family {
    match object {
        Object::Dc(_) | Object::MetaDc(_) => Family::Dc,
        Object::Metafile(_) => Family::Metafile,
        Object::Bitmap(..) => Family::Bitmap,
        Object::Brush(_) => Family::Brush,
        Object::Palette(..) => Family::Palette,
        Object::Region(_) => Family::Region,
        Object::Pen(pen) if pen.ext => Family::ExtPen,
        Object::Pen(_) | Object::Font(..) | Object::ColorSpace(..) => Family::Other,
    }
}

impl Gdi {
    /// 前に登録して、もう消したハンドルの種類。
    ///
    /// # 契約
    /// - 拒む: 在るオブジェクトか、登録で返したことの無い番号なら `None`
    /// - 後: 消したオブジェクトの種類 @test(sake::guests gdigone::the_default_host_matches_windows)
    pub(super) fn gone(&self, handle: Hgdi) -> Option<Family> {
        if self.objects.contains_key(&handle) || !self.handles.covers(handle) {
            return None;
        }
        Family::from_handle(handle)
    }

    /// DeleteObject で消し、もう無いオブジェクトのハンドルか。選んだまま消したものは、まだ在る。
    ///
    /// # 契約
    /// - 後: 前に作って消した、DC でないオブジェクトか、どの DC にも選んでいない消したフォントなら `true` @test(sake::guests gdirandom::the_default_host_matches_windows)
    pub(super) fn is_deleted(&self, handle: Hgdi) -> bool {
        match self.get(handle) {
            Some(Object::Font(_, Life::Deleted)) => !self.in_use(handle),
            Some(_) => false,
            None => self.gone(handle).is_some_and(|family| family != Family::Dc),
        }
    }

    /// DeleteDC で消した DC のハンドルか。
    ///
    /// # 契約
    /// - 後: `retire_dc` で消した DC のハンドルなら `true` @test(sake::guests fontselect::the_default_host_matches_windows)
    #[must_use]
    pub fn is_dead_dc(&self, handle: Hgdi) -> bool {
        self.dead_dcs.contains(&handle)
    }
}
