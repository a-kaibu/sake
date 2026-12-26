//! フラグの変更 (`Update`) の値: 作った値が `mask` の中へ切り詰められ、読み出しがそれを返し、
//! 適用が `mask` の外のフラグを変えない。週次の変異試験が、Kani の証明だけが見ていた読み出しを
//! 0 や 1 に変えても試験が落ちないことを見つけたので、ここで確かめる。

use proptest::prelude::*;
use sake_cpu::alu::Update;
use sake_cpu::Flags;

proptest! {
    #[test]
    fn an_update_keeps_its_bits_inside_the_mask(mask in any::<u32>(), value in any::<u32>(), undefined in any::<u32>(), flags in any::<u32>()) {
        let update = Update::new(sake_cpu::Masked { mask, value }, undefined);
        prop_assert_eq!(update.mask(), mask);
        prop_assert_eq!(update.value(), value & mask);
        prop_assert_eq!(update.undefined(), undefined & mask);
        let narrowed = update.within(0x0000_00FF);
        prop_assert_eq!(narrowed.mask(), mask & 0xFF);
        prop_assert_eq!(narrowed.value(), value & mask & 0xFF);
        let before = Flags::from_bits(flags);
        prop_assert_eq!(update.apply(before).bits(), (before.bits() & !mask) | (value & mask));
    }
}
