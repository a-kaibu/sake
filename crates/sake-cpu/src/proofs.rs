//! Kani の証明。sake-cpu は `arithmetic_side_effects` を clippy で禁じていない (演算の意味を
//! そのまま書くため)。その代わり、演算と解読が全ての入力で止まらない (panic しない) こと、
//! 結果が幅に収まることを、ここで全ての入力について確かめる。
//!
//! `sake-ci kani` が解く。

use crate::alu::{self, Bcd, DivideError, Shift};
use crate::decode::parts;
use crate::inst::AddrSize;
use crate::segmented::{Reach, Rights, Segment, Touch};
use crate::state::{Flags, Width};

mod x87;
use self::x87::{any_f80, any_rounding, f80_add_never_panics, f80_mul_never_panics, any_division, any_root, f80_div_never_panics, f80_sqrt_never_panics, f80_conversions_never_panic, fpu_words_round_trip, f80_scale_never_panics};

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

/// 範囲: 全ての幅、全ての 32 ビットの値、全てのキャリー。
#[kani::proof]
#[kani::unwind(1)]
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

/// 範囲: 全ての幅、全ての 32 ビットの値 (INC・DEC・NEG・論理演算)。
#[kani::proof]
#[kani::unwind(5)]
fn unary_operations_stay_in_width() {
    let width = any_width();
    let a: u32 = kani::any();
    for (result, update) in [alu::inc(width, a), alu::dec(width, a), alu::neg(width, a), alu::logic(width, a)] {
        assert_eq!(result & !width.mask(), 0);
        assert_eq!(update.value() & !update.mask(), 0);
    }
}

/// 範囲: 全ての種類、全ての幅、全ての値、全ての回数、全てのフラグ。
#[kani::proof]
#[kani::unwind(1)]
fn shifts_never_panic_and_stay_in_width() {
    let width = any_width();
    let (a, count, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (result, update) = alu::shift(any_shift(), width, a, alu::Turns(count), Flags::from_bits(flags));
    assert_eq!(result & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
    let (result, update) = alu::double_shift(kani::any(), width, a, alu::Filler(kani::any()), alu::Turns(count));
    assert_eq!(result & !width.mask(), 0);
    assert_eq!(update.value() & !update.mask(), 0);
}

/// 切り詰めた回数が 0 でなければ、どのシフト・回転も CF と OF を書き、回数が 1 でなければ
/// OF を未定義とする (回転の幅の倍数の回数でも、実機は OF を書く)。
#[kani::proof]
#[kani::unwind(1)]
fn shifts_write_carry_and_overflow_when_the_count_is_not_zero() {
    let width = any_width();
    let (a, count, flags): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (_, update) = alu::shift(any_shift(), width, a, alu::Turns(count), Flags::from_bits(flags));
    let masked = count & 31;
    if masked != 0 {
        assert_eq!(update.mask() & (Flags::CF | Flags::OF), Flags::CF | Flags::OF);
    }
    if masked > 1 {
        assert_eq!(update.undefined() & Flags::OF, Flags::OF);
    }
}

/// 範囲: 全ての幅、全ての 32 ビットの値。
#[kani::proof]
#[kani::unwind(3)]
fn multiplications_never_panic_and_stay_in_width() {
    let width = any_width();
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    for (pair, _) in [alu::mul(width, a, b), alu::imul(width, a, b)] {
        assert_eq!(pair.high & !width.mask(), 0);
    }
    let (low, _) = alu::imul_truncating(width, a, b);
    assert_eq!(low & !width.mask(), 0);
}

/// 16・32 ビットは SAT の割り算の回路が大きく、CI の時間に収まらない。その幅は
/// tests/exec.rs の性質試験と、checks/x86-oracle の実 CPU との比較が確かめる。商と余りを照らす式は、回路が小さくて済む 16 ビットで書く。
#[kani::proof]
#[kani::unwind(1)]
fn unsigned_division_is_exact_in_8_bits() {
    let (low, high, divisor): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let byte = |value: u32| u16::from(value.to_le_bytes()[0]);
    let (upper, lower, by) = (byte(high), byte(low), byte(divisor));
    match alu::div(Width::W8, alu::Pair { low, high }, divisor) {
        Ok((pair, _)) => {
            assert!(by != 0 && upper < by);
            assert!(pair.low <= 0xFF && pair.high <= 0xFF);
            let (quotient, rest) = (byte(pair.low), byte(pair.high));
            assert!(rest < by);
            // 255 * 255 + 254 は 16 ビットに収まる。
            assert_eq!(quotient * by + rest, upper << 8 | lower);
        }
        Err(DivideError::ByZero) => assert_eq!(by, 0),
        // 商が 8 ビットに収まらないのは、被除数の上の桁が除数以上のときだけ。
        Err(DivideError::Overflow) => assert!(by != 0 && upper >= by),
    }
}

/// 範囲: 全ての幅、全ての被除数と除数。
#[kani::proof]
#[kani::unwind(1)]
fn signed_division_never_panics() {
    let width = any_width();
    let (low, high, divisor): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match alu::idiv(width, alu::Pair { low, high }, divisor) {
        Ok((pair, _)) => {
            assert_eq!(pair.low & !width.mask(), 0);
            assert_eq!(pair.high & !width.mask(), 0);
        }
        Err(DivideError::ByZero) => assert_eq!(divisor & width.mask(), 0),
        Err(DivideError::Overflow) => assert_ne!(divisor & width.mask(), 0),
    }
}

/// 範囲: 全ての幅、全ての値、両方の向き。
#[kani::proof]
#[kani::unwind(1)]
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

/// 接頭辞の読み取り。その後の続き (命令の番号から先) は、記号的な 15 バイトの列で解くと
/// 証明器のメモリが CI の上限を超える (手元の 15 GB でも足りない)。続きは
/// tests/decode.rs が、先頭 3 バイトの全ての組み合わせと無作為な列で確かめる。
#[kani::proof]
#[kani::unwind(17)]
fn decode_prefixes_never_panic() {
    let bytes: [u8; 15] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    if let Ok((at, _)) = parts::prefixes(&bytes[..len]) {
        assert!(at > 0);
        assert!(usize::from(at) <= len);
    }
}

/// 10 進の補正は、AAM の底が 0 のとき以外は必ず 16 ビットの値と状態フラグを返す。
#[kani::proof]
#[kani::unwind(1)]
fn decimal_adjustments_stay_in_sixteen_bits() {
    let base: u8 = kani::any();
    let op = match kani::any::<u8>() % 6 {
        0 => Bcd::Daa,
        1 => Bcd::Das,
        2 => Bcd::Aaa,
        3 => Bcd::Aas,
        4 => Bcd::Aam(base),
        _ => Bcd::Aad(base),
    };
    match alu::bcd(op, u32::from(kani::any::<u16>()), Flags::from_bits(kani::any())) {
        Ok((ax, update)) => {
            assert!(ax <= 0xFFFF);
            assert_eq!(update.value() & !update.mask(), 0);
            assert_eq!(update.mask(), Flags::STATUS);
        }
        Err(why) => assert!(why == DivideError::ByZero && op == Bcd::Aam(0)),
    }
}

/// セグメントが許した範囲は、全てのバイトが上限の内側 (下へ伸びるなら上限の外で幅の端まで) にあり、線形番地は基底からの差が
/// 位置と同じで、権利の無いアクセスは拒む。
#[kani::proof]
#[kani::unwind(1)]
fn segment_ranges_stay_inside_the_limits() {
    let (writable, down, readable): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let rights = match kani::any::<u8>() % 3 {
        0 => Rights::Data { writable, down },
        1 => Rights::Code { readable },
        _ => Rights::Unusable,
    };
    let touch = match kani::any::<u8>() % 3 {
        0 => Touch::Read,
        1 => Touch::Write,
        _ => Touch::Execute,
    };
    let size = if kani::any() { AddrSize::A16 } else { AddrSize::A32 };
    let segment = Segment { selector: kani::any(), base: kani::any(), limit: kani::any(), size, rights };
    let (offset, len): (u32, u32) = (kani::any(), kani::any());
    kani::assume(len >= 1);
    let byte: u32 = kani::any();
    kani::assume(byte < len);
    if let Some(linear) = segment.linear(Reach { offset, len }, touch) {
        assert_eq!(linear.wrapping_sub(segment.base), offset);
        let at = offset.checked_add(byte);
        let expands = matches!(rights, Rights::Data { down: true, .. });
        assert!(at.is_some_and(|at| if expands { at > segment.limit && at <= size.mask() } else { at <= segment.limit }));
        assert!(rights != Rights::Unusable);
        assert!(touch != Touch::Write || matches!(rights, Rights::Data { writable: true, .. }));
        assert!(touch != Touch::Read || rights != Rights::Code { readable: false });
    }
}
