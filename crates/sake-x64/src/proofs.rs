//! Kani の証明: 64 ビットの式が全ての値で止まらず (panic しない)、足し算と引き算は 128 ビットの算術と同じ値になる。
//! 32 ビットまでの幅は sake-cpu の証明が覆う。値の全ての意味は checks/x86-oracle/tests/x64.rs が実 CPU と比べる。
//!
//! `sake-ci kani` が解く。

use sake_cpu::Flags;

use crate::alu::{self, Operands, Shift};
use crate::decode::parts;
use crate::state::Width;

/// 範囲: 64 ビットの全ての値の組と全てのキャリー。
#[kani::proof]
#[kani::unwind(1)]
fn additions_and_subtractions_are_exact() {
    let (a, b, carry): (u64, u64, bool) = (kani::any(), kani::any(), kani::any());
    let (sum, update) = alu::add(Width::W64, Operands { a: a, b: b }, carry);
    let exact = u128::from(a) + u128::from(b) + u128::from(carry);
    assert_eq!(u128::from(sum) | u128::from(update.value() & Flags::CF) << 64, exact);
    let signed = i128::from(a.cast_signed()) + i128::from(b.cast_signed()) + i128::from(carry);
    assert_eq!(update.value() & Flags::OF != 0, signed != i128::from(sum.cast_signed()));
    let (difference, update) = alu::sub(Width::W64, Operands { a: a, b: b }, carry);
    assert_eq!(update.value() & Flags::CF != 0, u128::from(a) < u128::from(b) + u128::from(carry));
    let signed = i128::from(a.cast_signed()) - i128::from(b.cast_signed()) - i128::from(carry);
    assert_eq!(update.value() & Flags::OF != 0, signed != i128::from(difference.cast_signed()));
    // 引いた結果に引いた数を足すと元に戻る。
    assert_eq!(alu::add(Width::W64, Operands { a: difference, b: b }, carry).0, a);
}

/// 切り詰めた回数が 0 でなければ、どのシフト・回転も CF と OF を書く。
#[kani::proof]
#[kani::unwind(3)]
fn shifts_never_panic() {
    let (a, b, count, flags): (u64, u64, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let (result, update) = alu::shift(Shift::from_bits(kani::any()), Width::W64, a, count, Flags::from_bits(flags));
    let (double, second) = alu::double_shift(kani::any(), Width::W64, Operands { a, b }, count);
    for (result, update) in [(result, update), (double, second)] {
        assert_eq!(update.value() & !update.mask(), 0);
        if count & 63 == 0 {
            assert_eq!((result, update.mask()), (a, 0));
        } else {
            assert_eq!(update.mask() & (Flags::CF | Flags::OF), Flags::CF | Flags::OF);
        }
    }
}

/// 接頭辞だけで 15 バイトに届く列も、止まらずに断る。
#[kani::proof]
#[kani::unwind(17)]
fn prefixes_64_never_panic() {
    let bytes: [u8; 15] = kani::any();
    if let Ok((read, opcode)) = parts::prefixes(&bytes) {
        assert!(read >= 1 && read <= 15);
        assert_eq!(bytes[usize::from(read) - 1], opcode);
    }
}
