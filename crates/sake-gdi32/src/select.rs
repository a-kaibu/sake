//! SelectObject と CreateCompatibleDC の借りる表。処理は [`sake_gdi32_core::selecting::calls`]。

use sake::win::ctx::Ctx;
use sake_gdi32_core::selecting::calls::{Offered, Table};

use crate::{Bitmap, Gdi, Hgdi, Life, Object, Surface};

/// 選ぶ関数の借りる表。
pub(crate) fn selection<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut (dyn Table + 'static) {
    ctx.dll_mut()
}

impl Table for Gdi {
    fn offered(&self, object: Hgdi) -> Offered {
        match self.get(object) {
            Some(Object::Palette(..)) => Offered::Palette { stock: self.is_stock(object) },
            Some(Object::Bitmap(Bitmap::Artwork(_), _)) => Offered::Artwork,
            Some(Object::Bitmap(_, owner)) => Offered::Bitmap { owner: *owner },
            Some(Object::Brush(_) | Object::Pen(_) | Object::Font(_, Life::Live)) => Offered::Tool,
            Some(Object::Font(_, Life::Deleted) | Object::ColorSpace(_, Life::Deleted)) => Offered::Deleted,
            Some(Object::ColorSpace(_, Life::Live)) => Offered::ColorSpace,
            Some(Object::Dc(_) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => Offered::Unselectable,
        }
    }

    fn is_font(&self, object: Hgdi) -> bool {
        matches!(self.get(object), Some(Object::Font(..)))
    }

    fn is_deleted(&self, object: Hgdi) -> bool {
        self.is_deleted(object)
    }

    fn holds_bitmap(&self, dc: Hgdi) -> Option<bool> {
        self.dc_ref(dc).map(|state| state.bitmap().is_some())
    }

    fn pick(&mut self, dc: Hgdi, object: Hgdi) -> Option<Hgdi> {
        self.pick(dc, object)
    }

    fn add_memory_dc(&mut self) -> Option<Hgdi> {
        let state = self.new_dc(Surface::Bitmap(self.default_bitmap()), None);
        self.insert(Object::Dc(state))
    }
}
