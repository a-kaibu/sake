//! Kani の証明。sake-cpu は `arithmetic_side_effects` を clippy で禁じていない (演算の意味を
//! そのまま書くため)。その代わり、演算と解読が全ての入力で止まらない (panic しない) こと、
//! 結果が幅に収まることを、ここで全ての入力について確かめる。
//!
//! 各証明の展開の上限と範囲は `docs/proofs.tsv` に書き、`scripts/ci/kani.sh` が照合する。

use crate::alu::{self, DivideError, Shift};
use crate::decode::decode;
use crate::state::{Flags, Width};

fn any_width() -> Width {
    match kani::any::<u8>() % 3 {
        0 => Width::W8,
        1 => Width::W16,
        _ => Width::W32,
    }
}

fn any_shift() -> Shift {
    Shift::from_bits(kani::any())
}

#[kani::proof]
fn add_and_sub_stay_in_width() {
    let width = any_width();
    let (a, b, carry): (u32, u32, bool) = (kani::any(), kani::any(), kani::any());
    let (sum, update) = alu::add(width, a, b, carry);
    assert_eq!(sum & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
    let (difference, update) = alu::sub(width, a, b, carry);
    assert_eq!(difference & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
    // 引いた結果に引いた数を足すと元に戻る。
    assert_eq!(alu::add(width, difference, b, carry).0, a & width.mask());
}

#[kani::proof]
fn unary_operations_stay_in_width() {
    let width = any_width();
    let a: u32 = kani::any();
    for (result, update) in [alu::inc(width, a), alu::dec(width, a), alu::neg(width, a), alu::logic(width, a)] {
        assert_eq!(result & !width.mask(), 0);
        assert_eq!(update.value() & !update.mask(), 0);
    }
}

#[kani::proof]
fn shifts_never_panic_and_stay_in_width() {
    let width = any_width();
    let (a, count, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (result, update) = alu::shift(any_shift(), width, a, count, Flags::from_bits(flags));
    assert_eq!(result & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
    let (result, update) = alu::double_shift(kani::any(), width, a, kani::any(), count);
    assert_eq!(result & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
}

/// 切り詰めた回数が 0 でなければ、どのシフト・回転も CF と OF を書き、回数が 1 でなければ
/// OF を未定義とする (回転の幅の倍数の回数でも、実機は OF を書く)。
#[kani::proof]
fn shifts_write_carry_and_overflow_when_the_count_is_not_zero() {
    let width = any_width();
    let (a, count, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (_, update) = alu::shift(any_shift(), width, a, count, Flags::from_bits(flags));
    let masked = count & 31;
    if masked != 0 {
        assert_eq!(update.mask() & (Flags::CF | Flags::OF), Flags::CF | Flags::OF);
    }
    if masked > 1 {
        assert_eq!(update.undefined() & Flags::OF, Flags::OF);
    }
}

#[kani::proof]
fn multiplications_never_panic_and_stay_in_width() {
    let width = any_width();
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    for (pair, _) in [alu::mul(width, a, b), alu::imul(width, a, b)] {
        assert_eq!(pair.high & !width.mask(), 0);
    }
    let (low, _) = alu::imul_truncating(width, a, b);
    assert_eq!(low & !width.mask(), 0);
}

#[kani::proof]
fn unsigned_division_is_exact_when_it_succeeds() {
    let width = any_width();
    let (low, high, divisor): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match alu::div(width, low, high, divisor) {
        Ok((pair, _)) => {
            let mask = u64::from(width.mask());
            let dividend = ((u64::from(high) & mask) << width.bits()) | (u64::from(low) & mask);
            let divisor = u64::from(divisor) & mask;
            assert!(u64::from(pair.high) < divisor);
            assert_eq!(u64::from(pair.low) * divisor + u64::from(pair.high), dividend);
        }
        Err(DivideError::ByZero) => assert_eq!(divisor & width.mask(), 0),
        Err(DivideError::Overflow) => assert_ne!(divisor & width.mask(), 0),
    }
}

#[kani::proof]
fn signed_division_never_panics() {
    let width = any_width();
    let (low, high, divisor): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match alu::idiv(width, low, high, divisor) {
        Ok((pair, _)) => {
            assert_eq!(pair.low & !width.mask(), 0);
            assert_eq!(pair.high & !width.mask(), 0);
        }
        Err(DivideError::ByZero) => assert_eq!(divisor & width.mask(), 0),
        Err(DivideError::Overflow) => assert_ne!(divisor & width.mask(), 0),
    }
}

#[kani::proof]
fn bit_scan_finds_a_set_bit() {
    let width = any_width();
    let a: u32 = kani::any();
    let (found, _) = alu::bit_scan(kani::any(), width, a);
    match found {
        Some(bit) => {
            assert!(bit < width.bits());
            assert_ne!(a & width.mask() & (1 << bit), 0);
        }
        None => assert_eq!(a & width.mask(), 0),
    }
}

#[kani::proof]
#[kani::unwind(17)]
fn decode_never_panics() {
    let bytes: [u8; 15] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    if let Ok(inst) = decode(&bytes[..len], kani::any()) {
        assert!(usize::from(inst.len) <= len);
        assert!(inst.len > 0);
    }
}
