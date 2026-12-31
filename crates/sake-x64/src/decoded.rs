//! 解読の覚え: 直近に解読した命令を、番地とそのバイトと共に持つ。命令のバイトは毎回読み直して、解読した長さ分を
//! 比べるので、書き換えられたコードは解読し直す。解読はその長さより先のバイトを見ない。

use alloc::boxed::Box;
use alloc::vec;

use sake_num::{Absent, OrAbsent as _};

use crate::decode::{DecodeError, MAX_LEN, decode};
use crate::inst::Inst;

/// 覚える枠の数 (2 の冪)。
const SLOTS: usize = 16384;

/// 覚えた一つの命令。
#[derive(Clone, Copy)]
struct Entry {
    rip: u64,
    /// 命令のバイト (小さい順。命令より後は 0)。
    word: u128,
    inst: Inst,
}

impl Entry {
    /// この覚えが、`rip` から読めた `len` バイトの `bytes` の命令か。
    fn answers(&self, bytes: &[u8; WINDOW], len: u8, rip: u64) -> bool {
        self.rip == rip && self.inst.len <= len && self.word == first(bytes, self.inst.len)
    }
}

/// 解読の覚え。
pub struct Decoded {
    slots: Box<[Option<Entry>]>,
}

impl Default for Decoded {
    fn default() -> Decoded {
        Decoded { slots: vec![None; SLOTS].into_boxed_slice() }
    }
}

/// 命令の読み出しの長さ。
const WINDOW: usize = 15;

/// `bytes` の先頭 `len` バイト (小さい順。後は 0)。
fn first(bytes: &[u8; WINDOW], len: u8) -> u128 {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o] = *bytes;
    let word = u128::from_le_bytes([a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, 0]);
    word & !u128::MAX.wrapping_shl(u32::from(len).wrapping_mul(8))
}

impl Decoded {
    /// `rip` から読めた `len` バイトの `bytes` の解読。
    ///
    /// # Errors
    ///
    /// [`decode`] と同じ。
    ///
    /// # 契約
    /// - 拒む: [`decode`] と同じ
    /// - 後: 何を覚えていても [`decode`] と同じ答え @test(remembering_answers_what_decoding_answers)
    pub fn decode(&mut self, bytes: &[u8; WINDOW], len: u8, rip: u64) -> Result<Inst, DecodeError> {
        let [low, high, ..] = rip.to_le_bytes();
        let at = usize::from(u16::from_le_bytes([low, high])) % SLOTS;
        if let Some(inst) = self.remembered(at, bytes, len, rip) {
            return Ok(inst);
        }
        let inst = decode(bytes.get(..usize::from(len)).absent(Absent::PastEnd, bytes), rip)?;
        if let Some(slot) = self.slots.get_mut(at) {
            *slot = Some(Entry { rip, word: first(bytes, inst.len), inst });
        }
        Ok(inst)
    }

    /// 枠 `at` の覚えが `rip` から読めた命令のものなら、その解読。
    fn remembered(&self, at: usize, bytes: &[u8; WINDOW], len: u8, rip: u64) -> Option<Inst> {
        let entry = (*self.slots.get(at)?)?;
        entry.answers(bytes, len, rip).then_some(entry.inst)
    }
}

const _: () = assert!(MAX_LEN == 15);

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// 同じ番地を違うバイトで何度引いても、覚えの無い解読と同じ答え。番地とバイトは少ない候補から選び、当たりも起こす。
        #[test]
        fn remembering_answers_what_decoding_answers(asked in proptest::collection::vec((0u64..4, 0usize..6, 0u8..=15), 1..64), pool in proptest::array::uniform6(proptest::array::uniform15(any::<u8>()))) {
            let mut decoded = Decoded::default();
            for (place, which, len) in asked {
                let rip = u64::try_from(SLOTS).map_or(0, |slots| place.wrapping_mul(slots)).wrapping_add(0x1000);
                let Some(bytes) = pool.get(which) else { continue };
                let read = bytes.get(..usize::from(len)).unwrap_or(bytes);
                prop_assert_eq!(decoded.decode(bytes, len, rip), decode(read, rip));
            }
        }
    }
}
