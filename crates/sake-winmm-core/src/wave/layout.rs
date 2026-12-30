//! WAVEHDR の欄の位置。lpData・dwUser・lpNext・reserved は番地の幅なので、x64 では欄がずれる。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

/// WAVEHDR の大きさと欄の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 構造体の大きさ。
    pub size: u32,
    /// dwBufferLength。
    pub length: u32,
    /// dwFlags。
    pub flags: u32,
    /// dwLoops。
    pub loops: u32,
}

/// 幅 `word` の WAVEHDR の欄の位置 (lpData はどちらも先頭)。
#[must_use]
pub const fn layout(word: Word) -> Layout {
    match word {
        Word::Narrow => Layout { size: 32, length: 4, flags: 16, loops: 20 },
        Word::Wide => Layout { size: 48, length: 8, flags: 24, loops: 28 },
    }
}

/// WAVEHDR の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// lpData。4 GiB を超える番地は、読めない番地 (すべて 1) にする。
    pub data: u32,
    /// dwBufferLength。
    pub len: u32,
    /// dwFlags。
    pub flags: u32,
    /// dwLoops。
    pub loops: u32,
}

impl Layout {
    /// 構造体のバイト `bytes` の欄。欄が中身の後ろにあれば 0。
    #[must_use]
    pub fn header(self, bytes: &[u8]) -> Header {
        let field = |at: u32| u32::from_le_bytes(bytes.get(sake_num::host_len(at)..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; 4]));
        // lpData の上の半分 (32 ビットの構造体では dwBufferLength の位置なので、幅が広いときだけ見る)。
        let high = if self.length > 4 { field(4) } else { 0 };
        Header { data: if high == 0 { field(0) } else { u32::MAX }, len: field(self.length), flags: field(self.flags), loops: field(self.loops) }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// 欄は構造体の中にあって重ならず順に並び、書いた値を読み戻す。
        #[test]
        fn headers_are_read_from_their_fields(wide: bool, data: u32, len: u32, flags: u32, loops: u32, high in 0u32..2) {
            let layout = layout(if wide { Word::Wide } else { Word::Narrow });
            prop_assert!(4 <= layout.length && layout.length < layout.flags && layout.flags < layout.loops && layout.loops < layout.size);
            let mut bytes = vec![0; 48];
            for (at, value) in [(0, data), (4, high), (layout.length, len), (layout.flags, flags), (layout.loops, loops)] {
                for (byte, new) in bytes.iter_mut().skip(sake_num::host_len(at)).zip(value.to_le_bytes()) {
                    *byte = new;
                }
            }
            let data = if wide && high != 0 { u32::MAX } else { data };
            prop_assert_eq!(layout.header(&bytes), Header { data, len, flags, loops });
        }
    }
}
