//! シフトと回転。

use crate::state::{Flags, Masked, Width};
use super::{Update, low32, low32_signed, signed, szp, when, wide};

/// シフトと回転の種類。命令の中の 3 ビットの番号の順 (6 は 4 と同じ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// 左回転。
    Rol,
    /// 右回転。
    Ror,
    /// キャリーを含む左回転。
    Rcl,
    /// キャリーを含む右回転。
    Rcr,
    /// 左シフト。
    Shl,
    /// 論理右シフト。
    Shr,
    /// 算術右シフト。
    Sar,
}

impl Shift {
    /// 命令の中の 3 ビットの番号から決める。
    ///
    /// # 契約
    /// - 後: 番号の下位 3 ビットのシフトの種類 (6 は 4 と同じ左シフト) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn from_bits(bits: u8) -> Shift {
        match bits & 7 {
            0 => Shift::Rol,
            1 => Shift::Ror,
            2 => Shift::Rcl,
            3 => Shift::Rcr,
            5 => Shift::Shr,
            7 => Shift::Sar,
            _ => Shift::Shl,
        }
    }
}

/// 最上位ビットが立っているか。
pub(super) const fn msb(width: Width, value: u32) -> bool {
    value & width.sign() != 0
}

/// 回数が 1 でないときに未定義になる OF を含めた、シフトの未定義ビット。
pub(super) const fn shift_undefined(count: u32) -> u32 {
    Flags::AF | when(count != 1, Flags::OF)
}

/// ずらす・回す回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turns<T>(pub T);

/// 二つの値をつないだシフトで、空いた所を埋める側の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filler(pub u32);

/// シフト・回転。`count` は下位 5 ビットだけを使う。`flags` はキャリーつき回転が読む。
///
/// # 契約
/// - 後: 回数の下位 5 ビットでずらした・回した幅 `width` の値とフラグの変更。回数が 0 なら値はそのままでフラグを変えない。キャリーつき回転は `flags` の CF を読む @test(the_reference_interpreter_matches_the_real_cpu) @kani(shifts_never_panic_and_stay_in_width) @kani(shifts_write_carry_and_overflow_when_the_count_is_not_zero)
#[must_use]
pub const fn shift(op: Shift, width: Width, a: u32, Turns(count): Turns<u32>, flags: Flags) -> (u32, Update) {
    let a = a & width.mask();
    // 下位 5 ビット (& 31 と同じ。篩型の検査器が範囲を追えるよう剰余で書く)。
    let count = count % 32;
    if count == 0 {
        return (a, Update::NONE);
    }
    let bits = width.bits();
    match op {
        Shift::Shl => {
            let shifted = wide(a) << count;
            let result = low32(shifted) & width.mask();
            let carry = (shifted >> bits) & 1 != 0;
            let value = szp(width, result) | when(carry, Flags::CF) | when(msb(width, result) != carry, Flags::OF);
            (result, Update::new(Masked { mask: Flags::STATUS, value }, shift_undefined(count)))
        }
        Shift::Shr => {
            let carry = (wide(a) >> (count - 1)) & 1 != 0;
            let result = low32(wide(a) >> count);
            let value = szp(width, result) | when(carry, Flags::CF) | when(msb(width, a), Flags::OF);
            (result, Update::new(Masked { mask: Flags::STATUS, value }, shift_undefined(count)))
        }
        Shift::Sar => {
            let wide_a = signed(width, a);
            let carry = (wide_a >> (count - 1)) & 1 != 0;
            let result = low32_signed(wide_a >> count) & width.mask();
            let value = szp(width, result) | when(carry, Flags::CF);
            (result, Update::new(Masked { mask: Flags::STATUS, value }, shift_undefined(count)))
        }
        Shift::Rol => {
            let by = count % bits;
            let result = if by == 0 { a } else { ((a << by) | (a >> (bits - by))) & width.mask() };
            let carry = result & 1 != 0;
            let value = when(carry, Flags::CF) | when(msb(width, result) != carry, Flags::OF);
            (result, Update::new(Masked { mask: Flags::CF | Flags::OF, value }, when(count != 1, Flags::OF)))
        }
        Shift::Ror => {
            let by = count % bits;
            let result = if by == 0 { a } else { ((a >> by) | (a << (bits - by))) & width.mask() };
            let carry = msb(width, result);
            let next = result & (width.sign() >> 1) != 0;
            let value = when(carry, Flags::CF) | when(carry != next, Flags::OF);
            (result, Update::new(Masked { mask: Flags::CF | Flags::OF, value }, when(count != 1, Flags::OF)))
        }
        Shift::Rcl | Shift::Rcr => {
            // キャリーを最上位に足した bits + 1 ビットの回転。
            let ring = bits + 1;
            // 回数が 9 または 17 の倍数でも、切り詰めた回数が 0 でなければ実機は OF を書く
            // (未定義の値として)。CF と結果は回転しないのと同じになる。
            let by = count % ring;
            // 下位 ring (= bits + 1) ビットが全て 1。
            let all = u64::MAX >> (63 - bits);
            let joined = wide(a) | (if flags.any(Flags::CF) { 1u64 << bits } else { 0 });
            let rotated = match op {
                Shift::Rcl => ((joined << by) | (joined >> (ring - by))) & all,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                    ((joined >> by) | (joined << (ring - by))) & all
                }
            };
            let result = low32(rotated) & width.mask();
            let carry = (rotated >> bits) & 1 != 0;
            let overflow = match op {
                Shift::Rcl => msb(width, result) != carry,
                Shift::Rol | Shift::Ror | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                    msb(width, result) != (result & (width.sign() >> 1) != 0)
                }
            };
            let value = when(carry, Flags::CF) | when(overflow, Flags::OF);
            (result, Update::new(Masked { mask: Flags::CF | Flags::OF, value }, when(count != 1, Flags::OF)))
        }
    }
}

/// 二つの値をつないだシフト (SHLD・SHRD)。`count` は下位 5 ビットだけを使う。
///
/// 16 ビットで回数が 16 を超えるとき、仕様は結果もフラグも定めていない。ここでは
/// `a`・`b`・`a` をつないだ列をずらす (回数が 16 以下なら仕様どおりになる)。
///
/// # 契約
/// - 後: `a` と `b` をつないで回数の下位 5 ビットだけずらした幅 `width` の値と、フラグの変更 (回数が幅を超えれば状態フラグは全て未定義)。回数が 0 なら値はそのままでフラグを変えない @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
pub const fn double_shift(left: bool, width: Width, a: u32, Filler(b): Filler, Turns(count): Turns<u32>) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    // 下位 5 ビット (& 31 と同じ。篩型の検査器が範囲を追えるよう剰余で書く)。
    let count = count % 32;
    if count == 0 {
        return (a, Update::NONE);
    }
    let bits = width.bits();
    let wild = when(count > bits, Flags::STATUS);
    let (result, carry) = if left {
        // 上から a、b、a の順につなぐ (幅が 32 のときは a、b だけで足りる)。
        let joined = if bits == 32 { (wide(a) << 32) | wide(b) } else { (wide(a) << 32) | (wide(b) << 16) | wide(a) };
        let top = if bits == 32 { 64 } else { 48 };
        let carry = (joined >> (top - count)) & 1 != 0;
        let shifted = joined << count;
        (low32(shifted >> (top - bits)) & width.mask(), carry)
    } else {
        let joined = if bits == 32 { (wide(b) << 32) | wide(a) } else { (wide(a) << 32) | (wide(b) << 16) | wide(a) };
        let carry = (joined >> (count - 1)) & 1 != 0;
        (low32(joined >> count) & width.mask(), carry)
    };
    let overflow = (a ^ result) & width.sign() != 0;
    let value = szp(width, result) | when(carry, Flags::CF) | when(overflow, Flags::OF);
    (result, Update::new(Masked { mask: Flags::STATUS, value }, shift_undefined(count) | wild))
}
