//! 他の DLL の処理 (`sake` に依存しない crate) が GDI の物について尋ねることの答え。

use sake_winapi::device::DeviceContexts;

use crate::{Gdi, Hgdi, Object};

impl DeviceContexts for Gdi {
    fn is_dc(&self, handle: u32) -> Option<bool> {
        self.get(Hgdi(handle)).map(|object| matches!(object, Object::Dc(_)))
    }
}
