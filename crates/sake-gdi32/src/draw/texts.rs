//! GDI で描いた文字の覚えの置き場。処理は [`sake_gdi32_core::drawing::texts`]。

use sake_gdi32_core::drawing::texts::Remembering;
use sake_gdi32_core::windowed::written::Written;
use sake_num::{Absent, OrAbsent as _};

use crate::Gdi;

impl Remembering for Gdi {
    fn scanned(&mut self) -> &mut sake_gdi32_core::blt::Scanned {
        &mut self.scanned
    }

    fn memory_texts(&self, bitmap: crate::Hgdi) -> &[Written] {
        self.memory_texts.get(&bitmap).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    fn memory_texts_mut(&mut self, bitmap: crate::Hgdi) -> &mut Vec<Written> {
        self.memory_texts.entry(bitmap).or_default()
    }
}

impl Gdi {
    /// ビットマップ `bitmap` の文字の覚えを捨てる。
    pub(crate) fn forget_texts(&mut self, bitmap: crate::Hgdi) {
        self.memory_texts.remove(&bitmap);
    }
}
