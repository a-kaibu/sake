//! SSSE3・SSE4.1 の整数の命令の計算の性質 (実 CPU との突き合わせは checks/x86-oracle)。

use proptest::prelude::*;
use sake_cpu::sse::extended::test_bits;
use sake_cpu::Operands;
use sake_cpu::Flags;
use sake_cpu::inst::sse::{Blend, Choice, Extended};

proptest! {
    /// 即値で欄を選ぶ命令の各バイトは、選ばれた側の同じ位置のバイト。
    #[test]
    fn blends_take_each_lane_from_one_operand(first in any::<u128>(), second in any::<u128>(), select in any::<u8>()) {
        for (blend, bytes) in [(Blend::Words, 2), (Blend::Singles, 4), (Blend::Doubles, 8)] {
            let value = Extended::Blend(blend, select).apply(Operands { a: first, b: second }).to_le_bytes();
            for (at, byte) in value.iter().enumerate() {
                let chosen = if (select >> (at / bytes)) & 1 == 0 { first } else { second };
                prop_assert_eq!(*byte, chosen.to_le_bytes()[at]);
            }
        }
    }

    /// PALIGNR は、二つ目を下、一つ目を上に並べた 32 バイトの、即値の位置からの 16 バイト (外は 0)。
    #[test]
    fn alignment_reads_the_joined_operands(first in any::<u128>(), second in any::<u128>(), by in 0u8..40) {
        let mut joined = [0u8; 64];
        joined[..16].copy_from_slice(&second.to_le_bytes());
        joined[16..32].copy_from_slice(&first.to_le_bytes());
        let value = Extended::AlignRight(by).apply(Operands { a: first, b: second }).to_le_bytes();
        prop_assert_eq!(value.as_slice(), &joined[usize::from(by)..usize::from(by) + 16]);
    }

    /// PTEST は ZF と CF だけを立て、他の状態のフラグを下ろす。
    #[test]
    fn testing_bits_sets_only_zero_and_carry(first in any::<u128>(), second in any::<u128>(), flags in any::<u32>()) {
        for first in [first, 0, second, !second] {
            let after = test_bits(Operands { a: first, b: second }).apply(Flags::from_bits(flags)).bits();
            prop_assert_eq!(after & Flags::ZF != 0, first & second == 0);
            prop_assert_eq!(after & Flags::CF != 0, second & !first == 0);
            prop_assert_eq!(after & (Flags::OF | Flags::SF | Flags::AF | Flags::PF), 0);
        }
    }

    /// 符号で選ぶ命令の各バイトは、覆いの欄の最上位のビットの立つ側から来る。
    #[test]
    fn blends_by_sign_follow_the_mask(first in any::<u128>(), second in any::<u128>(), mask in any::<u128>()) {
        for (choice, bytes) in [(Choice::Bytes, 1), (Choice::Singles, 4), (Choice::Doubles, 8)] {
            let value = choice.by_sign(Operands { a: first, b: second }, mask).to_le_bytes();
            for (at, byte) in value.iter().enumerate() {
                let top = mask.to_le_bytes()[at / bytes * bytes + bytes - 1];
                let chosen = if top & 0x80 == 0 { first } else { second };
                prop_assert_eq!(*byte, chosen.to_le_bytes()[at]);
            }
        }
    }
}
