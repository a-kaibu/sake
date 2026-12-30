//! 他の DLL の処理 (`sake` に依存しない crate) が GDI の物について尋ねることの答え。

use sake_winapi::device::DeviceContexts;

use crate::{Gdi, Hgdi, Object};

impl DeviceContexts for Gdi {
    fn is_dc(&self, handle: u32) -> Option<bool> {
        self.get(Hgdi(handle)).map(|object| matches!(object, Object::Dc(_)))
    }

    fn program_clip(&self, handle: u32) -> Option<Vec<[i64; 4]>> {
        crate::draw::program_clip(self, Hgdi(handle)).map(|rects| rects.iter().map(|rect| [rect.left, rect.top, rect.right, rect.bottom]).collect())
    }
}
