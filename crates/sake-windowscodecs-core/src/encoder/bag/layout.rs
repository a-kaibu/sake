//! PROPBAG2 と VARIANT の、幅ごとの並び。

use sake_winapi::word::Word;

use crate::encoder::options::Property;

/// 幅ごとの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    /// PROPBAG2 の大きさ。
    pub propbag: u32,
    /// PROPBAG2 の名前の欄の位置。
    pub name: u32,
    /// VARIANT の大きさ。
    pub variant: u32,
}

impl Layout {
    pub(super) const fn of(word: Word) -> Self {
        match word {
            Word::Narrow => Layout { propbag: 32, name: 12, variant: 16 },
            Word::Wide => Layout { propbag: 40, name: 16, variant: 24 },
        }
    }

    /// 名前が `name` の番地にある `property` の PROPBAG2。dwType は PROPBAG2_TYPE_DATA で、clsid は 0。
    pub(super) fn info(self, property: &Property, name: u32) -> Vec<u8> {
        let mut bytes = vec![0; sake_num::host_len(self.propbag)];
        let mut put = |at: u32, value: &[u8]| {
            for (slot, &byte) in bytes.iter_mut().skip(sake_num::host_len(at)).zip(value) {
                *slot = byte;
            }
        };
        put(0, &1_u32.to_le_bytes());
        put(4, &property.holds.kind().to_le_bytes());
        put(8, &property.hint.to_le_bytes());
        put(self.name, &name.to_le_bytes());
        bytes
    }
}

/// 種類 `kind` で値が `value` の VARIANT。
pub(super) fn variant(layout: Layout, kind: u16, value: u32) -> Vec<u8> {
    let mut bytes = vec![0; sake_num::host_len(layout.variant)];
    let head = kind.to_le_bytes().into_iter().chain([0; 6]).chain(value.to_le_bytes());
    for (slot, byte) in bytes.iter_mut().zip(head) {
        *slot = byte;
    }
    bytes
}
