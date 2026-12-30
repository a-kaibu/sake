//! 装置のビットマップを作る関数の表の行と、Gdi の表の結び付け。処理は [`sake_gdi32_core::making::calls`]。

use sake_gdi32_core::making::calls::{self, Making, Table};
use sake_gdi32_core::state::DcState;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::{Bitmap, Device, Gdi, Hgdi, Object, Surface};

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
