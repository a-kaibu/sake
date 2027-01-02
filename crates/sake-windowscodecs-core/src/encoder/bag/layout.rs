//! PROPBAG2 と VARIANT の、幅ごとの並び。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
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
    /// SAFEARRAY のデータの欄の位置。
    pub data: u32,
    /// SAFEARRAY の範囲の位置。
    pub bounds: u32,
}

impl Layout {
    pub(super) const fn of(word: Word) -> Self {
        match word {
            Word::Narrow => Layout { propbag: 32, name: 12, variant: 16, data: 12, bounds: 16 },
            Word::Wide => Layout { propbag: 40, name: 16, variant: 24, data: 16, bounds: 24 },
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

/// SAFEARRAY の記述の、この方法が読むところ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Description {
    /// 次元の数。
    pub dims: u16,
    /// 要素の大きさ。
    pub element: u32,
    /// データの番地。
    pub data: u32,
    /// 一つ目の次元の要素の数。
    pub count: u32,
    /// 一つ目の次元の下限。
    pub lower: i32,
}

impl Layout {
    /// `at` の SAFEARRAY を読む。番地の幅でデータから後の位置が変わる。
    pub(super) fn description(self, guest: &mut Guest<'_>, at: Va) -> Result<Description, Halt> {
        let [shape, element] = guest.words::<2>(at)?;
        let [data] = guest.words::<1>(at.wrapping_add(self.data))?;
        let [count, lower] = guest.words::<2>(at.wrapping_add(self.bounds))?;
        let [low, high, ..] = shape.to_le_bytes();
        Ok(Description { dims: u16::from_le_bytes([low, high]), element, data, count, lower: lower.cast_signed() })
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
