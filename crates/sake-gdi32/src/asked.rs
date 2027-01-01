//! 他の DLL の処理 (`sake` に依存しない crate) が GDI の物について尋ねることの答え。

use sake_winapi::device::{ChosenFont, DeviceContexts};

use crate::{Gdi, Hgdi, Object};
use sake_raster::gdi::map::{Mapping, Mode};

impl DeviceContexts for Gdi {
    fn is_dc(&self, handle: u32) -> Option<bool> {
        self.get(Hgdi(handle)).map(|object| matches!(object, Object::Dc(_)))
    }

    fn chosen_font(&self, handle: u32) -> Option<ChosenFont> {
        let dc = self.dc(Hgdi(handle))?;
        let Some(Object::Font(font, _)) = self.get(dc.font.handle()) else { return None };
        let map = dc.place().map();
        let plain = map.mode() == Mode::Text && map.world().map(f32::to_bits) == Mapping::INITIAL.world().map(f32::to_bits);
        Some(ChosenFont { logfont: font.logfont(), wide_face: font.wide_face(), plain })
    }

    fn program_clip(&self, handle: u32) -> Option<Vec<[i64; 4]>> {
        crate::draw::program_clip(self, Hgdi(handle)).map(|rects| rects.iter().map(|rect| [rect.left, rect.top, rect.right, rect.bottom]).collect())
    }
}
