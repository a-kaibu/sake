//! 解読の覚え: 直近に解読した命令を、番地とそのバイトと共に持つ。命令のバイトは毎回読み直して、解読した長さ分を
//! 比べるので、書き換えられたコードは解読し直す。解読はその長さより先のバイトを見ない。

use alloc::boxed::Box;
use alloc::vec;

use super::step::{decoded, fetch, run_stepping, step_decoded, Decoded};
use super::{Bus, Gate, Ran};
use crate::inst::Inst;
use crate::state::Cpu;

/// 覚える枠の数 (2 の冪)。
const SLOTS: usize = 16384;

/// 命令の読み出しの長さ。
const WINDOW: usize = 15;

/// 覚えた一つの命令。
#[derive(Clone, Copy)]
struct Entry {
    eip: u32,
    /// 命令のバイト (小さい順。命令より後は 0)。
    word: u128,
    inst: Inst,
}

/// 命令の読み出しの `bytes` の先頭 `len` バイト (小さい順。後は 0)。解読を覚える側が、覚えた命令とバイトを比べる値。
///
/// # 契約
/// - 後: 先頭 `len` バイトだけを残した値 @test(the_first_bytes_are_kept_and_the_rest_cleared)
#[must_use]
pub fn first(bytes: &[u8; WINDOW], len: u8) -> u128 {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o] = *bytes;
    let word = u128::from_le_bytes([a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, 0]);
    word & !u128::MAX.wrapping_shl(u32::from(len).wrapping_mul(8))
}

/// 解読の覚え。
pub struct Remembered {
    slots: Box<[Option<Entry>]>,
}

impl Default for Remembered {
    fn default() -> Remembered {
        Remembered { slots: vec![None; SLOTS].into_boxed_slice() }
    }
}

impl Remembered {
    /// 番地 `eip` の命令。何を覚えていても [`super::decode_at`] と同じ。
    ///
    /// # 契約
    /// - 後: [`super::decode_at`] と同じ答え @test(a_remembering_run_matches_the_plain_run)
    pub fn decode_at<B: Bus>(&mut self, bus: &mut B, eip: u32) -> Decoded {
        let (bytes, len, fault) = fetch(bus, eip);
        let [low, high, ..] = eip.to_le_bytes();
        let at = usize::from(u16::from_le_bytes([low, high])) % SLOTS;
        if let Some(&Some(entry)) = self.slots.get(at)
            && entry.eip == eip
            && entry.inst.len <= len
            && entry.word == first(&bytes, entry.inst.len)
        {
            return Decoded { eip, inst: Ok(entry.inst) };
        }
        let found = decoded(&bytes, (len, fault), eip);
        if let (Ok(inst), Some(slot)) = (found.inst, self.slots.get_mut(at)) {
            *slot = Some(Entry { eip, word: first(&bytes, inst.len), inst });
        }
        found
    }

    /// [`super::run`] と同じに進み、解読を覚える。
    ///
    /// # 契約
    /// - 後: [`super::run`] と同じ止まり方・命令の数・状態 @test(a_remembering_run_matches_the_plain_run)
    pub fn run<B: Bus>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Ran {
        run_stepping(cpu, bus, (gate, budget), |cpu, bus| {
            let decoded = self.decode_at(bus, cpu.eip);
            step_decoded(cpu, bus, decoded)
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Remembered, SLOTS, first};
    use crate::exec::{decode_at, run};
    use crate::state::Cpu;
    use sake_isa::{Bus, MemFault};

    /// 64 バイトの繰り返しに見えるメモリ。命令は自分を書き換えられる。
    #[derive(Clone, PartialEq, Eq, Debug)]
    struct Ram([u8; 64]);

    impl Bus for Ram {
        fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            for (offset, byte) in out.iter_mut().enumerate() {
                *byte = *self.0.get(slot(addr, offset)).unwrap();
            }
            Ok(())
        }

        fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            self.load(addr, out)
        }

        fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
            for (offset, &byte) in data.iter().enumerate() {
                *self.0.get_mut(slot(addr, offset)).unwrap() = byte;
            }
            Ok(())
        }
    }

    fn slot(addr: u32, offset: usize) -> usize {
        usize::try_from(addr).unwrap().wrapping_add(offset) % 64
    }

    proptest! {
        #[test]
        fn the_first_bytes_are_kept_and_the_rest_cleared(bytes in proptest::array::uniform15(any::<u8>()), len in 0_u8..=15) {
            let kept = first(&bytes, len).to_le_bytes();
            let (head, tail) = kept.split_at(usize::from(len));
            prop_assert_eq!(head, bytes.get(..usize::from(len)).unwrap());
            prop_assert!(tail.iter().all(|&byte| byte == 0));
        }

        /// 同じ覚えで何度引いても、覚えの無い解読と同じ答え。番地は同じ枠に重なるものから選ぶ。
        #[test]
        fn a_remembering_decode_matches_the_plain_decode(asked in proptest::collection::vec((0_u32..4, 0_usize..6), 1..64), pool in proptest::array::uniform6(proptest::array::uniform32(any::<u8>()))) {
            let mut remembered = Remembered::default();
            for (place, which) in asked {
                let eip = u32::try_from(SLOTS).unwrap().wrapping_mul(place);
                let mut ram = Ram([0; 64]);
                ram.0.get_mut(..32).unwrap().copy_from_slice(pool.get(which).unwrap());
                let expected = decode_at(&mut ram, eip);
                prop_assert_eq!(remembered.decode_at(&mut ram, eip), expected);
            }
        }

        /// 任意のバイト列 (自分を書き換えるものを含む) を、覚えの有り無しで同じに実行する。
        #[test]
        fn a_remembering_run_matches_the_plain_run(bytes in proptest::array::uniform32(any::<u8>()), eip in 0_u32..32) {
            let mut start = Ram([0x90; 64]);
            start.0.get_mut(..32).unwrap().copy_from_slice(&bytes);
            let (mut plain, mut kept) = (start.clone(), start);
            let (mut first, mut second) = (Cpu::new(eip), Cpu::new(eip));
            let mut remembered = Remembered::default();
            for _ in 0..4 {
                let expected = run(&mut first, &mut plain, None, 40);
                let got = remembered.run(&mut second, &mut kept, None, 40);
                prop_assert_eq!((got, &second, &kept), (expected, &first, &plain));
            }
        }
    }
}
