//! 装置のビットマップを作る関数と SelectObject・CreateCompatibleDC の借りる表。処理は [`sake_gdi32_core::making::calls`] と
//! [`sake_gdi32_core::selecting::calls`]。

use sake_gdi32_core::selecting::calls::{Offered, Table as Selected};
use sake_gdi32_core::making::calls::{self, Making, Table};
use sake_gdi32_core::state::DcState;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::{Bitmap, Device, Gdi, Hgdi, Life, Object, Surface};

/// 装置のビットマップを作る関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "CreateBitmap", pure(making) calls::create_bitmap),
    api!(Gdi32, "CreateBitmapIndirect", narrow pure(making) calls::create_bitmap_indirect),
    api!(Gdi32, "CreateCompatibleBitmap", pure(making) calls::create_compatible_bitmap),
    api!(Gdi32, "CreateDiscardableBitmap", narrow pure(making) calls::create_discardable_bitmap),
    api!(Gdi32, "CreateDIBitmap", narrow pure(making) calls::create_di_bitmap),
];

/// ビットマップを作る関数の借りる状態。
fn making<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Making<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Making { table: gdi, guest: Guest::new(env, process) }
}

impl Table for Gdi {
    fn default_bitmap(&self) -> Hgdi {
        Gdi::default_bitmap(self)
    }

    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        self.dc_ref(dc).map(DcState::surface)
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        Gdi::bitmap(self, handle)
    }

    fn add_bitmap(&mut self, bitmap: Device) -> Option<Hgdi> {
        self.insert(Object::Bitmap(Bitmap::Device(bitmap), None))
    }
}

/// 選ぶ関数の借りる表。
pub(crate) fn selection<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut (dyn Selected + 'static) {
    ctx.dll_mut()
}

impl Selected for Gdi {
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
