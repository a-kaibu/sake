//! シフトと回転。

use super::*;

/// シフトと回転。回数は幅が 64 なら下の 6 ビット、他は下の 5 ビット。
///
/// # 契約
/// - 後: 幅に収めた結果とフラグ。切り詰めた回数が 0 ならフラグは変えない @kani(shifts_never_panic) @test(random_instructions_match_the_cpu)
#[must_use]
pub const fn shift(op: Shift, width: Width, a: u64, count: u32, flags: Flags) -> (u64, Update) {
    if let Some(width) = narrow(width) {
        return widened(legacy::shift(op, width, low32(a), legacy::Turns(count), flags));
    }
    let count = count % 64;
    if count == 0 {
        return (a, Update::NONE);
    }
    // OF は回数が 1 のときだけ定義される。AF はシフトでは定義されず、回転は CF と OF だけを書く。
    let overflow_undefined = when(count != 1, Flags::OF);
    let (left, last) = (64u32.wrapping_sub(count), count.wrapping_sub(1));
    let (result, carry, overflow, rotates) = match op {
        Shift::Shl => {
            let (result, carry) = (a.wrapping_shl(count), a.wrapping_shr(left) & 1 != 0);
            (result, carry, msb(result) != carry, false)
        }
        Shift::Shr => (a.wrapping_shr(count), a.wrapping_shr(last) & 1 != 0, msb(a), false),
        Shift::Sar => (a.cast_signed().wrapping_shr(count).cast_unsigned(), a.cast_signed().wrapping_shr(last) & 1 != 0, false, false),
        Shift::Rol => {
            let result = a.rotate_left(count);
            let carry = result & 1 != 0;
            (result, carry, msb(result) != carry, true)
        }
        Shift::Ror => {
            let result = a.rotate_right(count);
            (result, msb(result), msb(result) != msb(result << 1), true)
        }
        Shift::Rcl | Shift::Rcr => {
            // キャリーを最上位に足した 65 ビットの回転。左へ count は右へ 65 - count と同じ。
            let right = match op {
                Shift::Rcl => 65u32.wrapping_sub(count),
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => count,
            };
            let ring = join(a, if flags.any(Flags::CF) { 1 } else { 0 });
            let rotated = split(ring.wrapping_shr(right) | ring.wrapping_shl(65u32.wrapping_sub(right)));
            let (result, carry) = (rotated.low, rotated.high & 1 != 0);
            let overflow = match op {
                Shift::Rcl => msb(result) != carry,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => msb(result) != msb(result << 1),
            };
            (result, carry, overflow, true)
        }
    };
    let written = when(carry, Flags::CF) | when(overflow, Flags::OF);
    if rotates {
        (result, Update::new(Masked { mask: Flags::CF | Flags::OF, value: written }, overflow_undefined))
    } else {
        (result, Update::new(Masked { mask: Flags::STATUS, value: szp(result) | written }, Flags::AF | overflow_undefined))
    }
}

/// 二つのレジスタにまたがるシフト (`left` なら SHLD、でなければ SHRD)。空いた所へ `b` が入る。
///
/// # 契約
/// - 後: 幅に収めた結果とフラグ。切り詰めた回数が 0 ならフラグは変えない @kani(shifts_never_panic) @test(random_instructions_match_the_cpu)
#[must_use]
pub const fn double_shift(left: bool, width: Width, operands: Operands<u64>, count: u32) -> (u64, Update) {
    let Operands { a, b } = operands;
    if let Some(width) = narrow(width) {
        return widened(legacy::double_shift(left, width, low32(a), legacy::Filler(low32(b)), legacy::Turns(count)));
    }
    let count = count % 64;
    if count == 0 {
        return (a, Update::NONE);
    }
    let (result, carry) = if left {
        (split(join(b, a).wrapping_shl(count)).high, a.wrapping_shr(64u32.wrapping_sub(count)) & 1 != 0)
    } else {
        (split(join(a, b).wrapping_shr(count)).low, a.wrapping_shr(count.wrapping_sub(1)) & 1 != 0)
    };
    let value = szp(result) | when(carry, Flags::CF) | when(msb(a ^ result), Flags::OF);
    (result, Update::new(Masked { mask: Flags::STATUS, value }, Flags::AF | when(count != 1, Flags::OF)))
}
