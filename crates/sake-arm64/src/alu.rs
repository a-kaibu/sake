//! 整数の演算の意味: 値とフラグだけで決まる純粋な関数。
//!
//! 値は幅 ([`Size`]) に切り詰めて返す。引数は幅の外のビットを読まない。

use crate::bits::{low32, low64, ones, sign_extend, signed128, wide, wide128};
use crate::inst::{Cond, CrcPoly, Extend, MemSize, Shift, Unary};
use crate::state::{Nzcv, Size};

/// `a + b + carry` と、その条件フラグ。引き算 `a - b` は `a + !b + 1` として求める。
///
/// # 契約
/// - 後: 幅 `size` の和と、N・Z・C (符号なしの桁上がり)・V (符号つきの桁あふれ) @kani(additions_stay_in_size) @kani(addition_flags_mean_what_the_comparisons_say)
///
/// 篩型で絞らない: 値はビットの並びで、2 の冪を法とする和はどの値もありうる
#[flux_rs::spec(fn(Size, u64, u64, bool) -> (u64, Nzcv))]
#[must_use]
pub const fn add_with_carry(size: Size, a: u64, b: u64, carry: bool) -> (u64, Nzcv) {
    let (a, b) = (size.cut(a), size.cut(b));
    let sum = wide128(a).wrapping_add(wide128(b)).wrapping_add(if carry { 1 } else { 0 });
    let result = size.cut(low64(sum));
    let flags = Nzcv {
        n: result & size.sign() != 0,
        z: result == 0,
        c: sum.wrapping_shr(size.bits()) != 0,
        v: (a ^ result) & (b ^ result) & size.sign() != 0,
    };
    (result, flags)
}

/// ビットごとの演算の結果 `value` の条件フラグ (C と V は 0)。
///
/// # 契約
/// - 後: N は最上位のビット、Z は 0 か、C と V は 0 @test(logic_flags_come_from_the_result)
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Size, u64) -> Nzcv)]
#[must_use]
pub const fn logic_flags(size: Size, value: u64) -> Nzcv {
    let value = size.cut(value);
    Nzcv { n: value & size.sign() != 0, z: value == 0, c: false, v: false }
}

/// 値 `value` を `amount` (幅のビット数を法とする) だけずらすか回す。
///
/// # 契約
/// - 後: 幅 `size` の結果 (ASR は最上位のビットで埋め、ROR は下から出たビットを上に入れる) @kani(shifts_match_their_definition)
///
/// 篩型で絞らない: 値はビットの並びで、量は幅を法として読む
#[flux_rs::spec(fn(Shift, Size, u64, u32) -> u64)]
#[must_use]
pub const fn shift(kind: Shift, size: Size, value: u64, amount: u32) -> u64 {
    match size {
        Size::W => {
            let value = low32(value);
            wide(match kind {
                Shift::Lsl => value.wrapping_shl(amount),
                Shift::Lsr => value.wrapping_shr(amount),
                Shift::Asr => value.cast_signed().wrapping_shr(amount).cast_unsigned(),
                Shift::Ror => value.rotate_right(amount % 32),
            })
        }
        Size::X => match kind {
            Shift::Lsl => value.wrapping_shl(amount),
            Shift::Lsr => value.wrapping_shr(amount),
            Shift::Asr => value.cast_signed().wrapping_shr(amount).cast_unsigned(),
            Shift::Ror => value.rotate_right(amount % 64),
        },
    }
}

/// 値 `value` の下位を広げて `amount` だけ左へずらす (拡張レジスタのオペランド)。
///
/// # 契約
/// - 後: `kind` の幅の下位を 0 か符号で 64 ビットへ広げ、`amount` (64 を法とする) だけ左へずらした値 @test(extensions_read_only_their_width)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Extend, u64, u32) -> u64)]
#[must_use]
pub const fn extend(kind: Extend, value: u64, amount: u32) -> u64 {
    let wide = match kind {
        Extend::Uxtb => value & 0xFF,
        Extend::Uxth => value & 0xFFFF,
        Extend::Uxtw => value & 0xFFFF_FFFF,
        Extend::Uxtx | Extend::Sxtx => value,
        Extend::Sxtb => sign_extend(value, 8),
        Extend::Sxth => sign_extend(value, 16),
        Extend::Sxtw => sign_extend(value, 32),
    };
    wide.wrapping_shl(amount)
}

/// ビットごとの演算の即値 (N・immr・imms) が表す値。表さない組なら `None` (命令は未定義)。
///
/// 長さ 2・4・8・16・32・64 の要素に、下から `S + 1` 個の 1 を置き、右へ `R` 回し、幅の全体へ繰り返す。
///
/// # 契約
/// - 拒む: 要素の長さが決まらない (N も imms の上位も 0)、要素が全て 1、W で N が 1 なら `None` @kani(logical_immediates_are_never_zero_or_all_ones)
/// - 後: 幅 `size` の即値 (0 と全て 1 にはならない) @kani(logical_immediates_are_never_zero_or_all_ones) @test(every_logical_immediate_is_a_distinct_repeated_run)
///
/// 篩型で絞らない: 欄の値はビットの並びで、下位 6 ビットだけを読む
#[flux_rs::spec(fn(Size, bool, u32, u32) -> Option<u64>)]
#[must_use]
pub const fn logical_immediate(size: Size, n: bool, immr: u32, imms: u32) -> Option<u64> {
    // 要素の長さは、N:NOT(imms) の一番上の 1 のビットの位置で決まる。
    let pattern = (if n { 64 } else { 0 }) | (!imms & 0x3F);
    let length: u32 = match pattern {
        64..=127 => 64,
        32..=63 => 32,
        16..=31 => 16,
        8..=15 => 8,
        4..=7 => 4,
        2..=3 => 2,
        _ => return None,
    };
    if length > size.bits() {
        return None;
    }
    let levels = length.wrapping_sub(1);
    let (s, r) = (imms & levels, immr & levels);
    if s == levels {
        return None;
    }
    let run = ones(s.wrapping_add(1));
    // 要素の中の右回し。r が 0 なら左へのずらしは要素の外へ出て、下のマスクで落ちる。
    let mut value = (run.wrapping_shr(r) | shift_out(run, length.wrapping_sub(r))) & ones(length);
    let mut filled = length;
    while filled < 64 {
        value |= value.wrapping_shl(filled);
        filled = filled.wrapping_mul(2);
    }
    Some(size.cut(value))
}

/// `value` を `amount` だけ左へずらす (64 以上なら 0)。
///
/// # 契約
/// - 後: ずらした値 (64 以上なら 0)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(u64, u32) -> u64)]
const fn shift_out(value: u64, amount: u32) -> u64 {
    match value.checked_shl(amount) {
        Some(value) => value,
        None => 0,
    }
}

/// ビット欄の移動 (SBFM・UBFM・BFM) が動かすビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMove {
    /// 右へ回した元の値から取るビット。
    pub copied: u64,
    /// 結果の中で欄が占める範囲 (外は 0・符号・元の値)。
    pub span: u64,
}

/// ビット欄の移動のマスク。
///
/// `imms >= immr` なら元のビット `immr..=imms` を下へ下ろし、そうでなければ元の下位 `imms + 1` ビットを
/// ビット `幅 - immr` へ上げる。
///
/// # 契約
/// - 後: 回した値から取るビットと、欄が占める範囲 (どちらも幅 `size` の中) @test(field_moves_match_their_two_shapes)
///
/// 篩型で絞らない: 欄の値はビットの並びで、幅を法として読む
#[flux_rs::spec(fn(Size, u32, u32) -> FieldMove)]
#[must_use]
pub const fn field_move(size: Size, immr: u32, imms: u32) -> FieldMove {
    let last = size.bits().wrapping_sub(1);
    let (r, s) = (immr & last, imms & last);
    let copied = shift(Shift::Ror, size, ones(s.wrapping_add(1)), r);
    let span = ones((s.wrapping_sub(r) & last).wrapping_add(1));
    FieldMove { copied, span }
}

/// `high:low` をつないだ値の、ビット `lsb` から幅ぶん (EXTR)。
///
/// # 契約
/// - 後: `high:low` を右へ `lsb` (幅を法とする) ずらした下位 @test(extraction_joins_two_registers)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Size, u64, u64, u32) -> u64)]
#[must_use]
pub const fn extract(size: Size, high: u64, low: u64, lsb: u32) -> u64 {
    let joined = wide128(size.cut(high)).wrapping_shl(size.bits()) | wide128(size.cut(low));
    size.cut(low64(joined.wrapping_shr(lsb & size.bits().wrapping_sub(1))))
}

/// 割り算 (0 の方向へ丸める)。0 で割ると 0 で、符号つきの最小値を -1 で割ると最小値のまま (例外は無い)。
///
/// # 契約
/// - 後: 幅 `size` の商 (除数が 0 なら 0、桁あふれは 2 の冪を法とする) @test(division_never_traps)
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Size, bool, u64, u64) -> u64)]
#[must_use]
pub const fn divide(size: Size, signed: bool, a: u64, b: u64) -> u64 {
    let (a, b) = (size.cut(a), size.cut(b));
    if !signed {
        return match a.checked_div(b) {
            Some(quotient) => quotient,
            None => 0,
        };
    }
    if b == 0 {
        return 0;
    }
    let (a, b) = (sign_extend(a, size.bits()).cast_signed(), sign_extend(b, size.bits()).cast_signed());
    size.cut(match a.checked_div(b) {
        Some(quotient) => quotient.cast_unsigned(),
        // 64 ビットの最小値を -1 で割った時だけ。
        None => a.cast_unsigned(),
    })
}

/// 64 ビットの積の上位 64 ビット。
///
/// # 契約
/// - 後: 128 ビットの積 (符号つきか符号なし) の上位 64 ビット @test(high_products_match_wide_multiplication)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(bool, u64, u64) -> u64)]
#[must_use]
pub const fn multiply_high(signed: bool, a: u64, b: u64) -> u64 {
    let (a, b) = if signed { (signed128(a), signed128(b)) } else { (wide128(a), wide128(b)) };
    low64(a.wrapping_mul(b).wrapping_shr(64))
}

/// 一つのレジスタの並べ替えと数え上げ。
///
/// # 契約
/// - 後: 幅 `size` の結果 @test(unary_operations_match_a_bit_by_bit_model)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Unary, Size, u64) -> u64)]
#[must_use]
pub const fn unary(op: Unary, size: Size, value: u64) -> u64 {
    let value = size.cut(value);
    // W の値を X の上半分に置いてから逆に並べると、結果は下半分に来る。
    let unused = 64u32.wrapping_sub(size.bits());
    match op {
        Unary::ReverseBits => value.reverse_bits().wrapping_shr(unused),
        Unary::ReverseBytes => value.swap_bytes().wrapping_shr(unused),
        Unary::ReverseBytesIn16 => (value & 0x00FF_00FF_00FF_00FF).wrapping_shl(8) | (value.wrapping_shr(8) & 0x00FF_00FF_00FF_00FF),
        Unary::ReverseBytesIn32 => value.swap_bytes().rotate_left(32),
        Unary::LeadingZeros => wide(value.leading_zeros().wrapping_sub(unused)),
        Unary::LeadingSigns => {
            // 最上位のビットと同じビットが、その下に続く数 (最上位のビット自身は数えない)。
            let signed = sign_extend(value, size.bits());
            let changes = signed ^ signed.wrapping_shl(1);
            // 下位のビットは必ず 0 が入るので、全て同じでも幅より 1 小さい数で止まるように 1 を立てておく。
            wide((changes | 1).leading_zeros().wrapping_sub(unused))
        }
    }
}

/// CRC-32 (反転したビットの順) を、値の下位のバイトから順に進める。
///
/// # 契約
/// - 後: `crc` を `value` の下位 `width` で進めた CRC @test(crc_matches_the_published_check_values)
///
/// 篩型で絞らない: CRC はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(CrcPoly, MemSize, u32, u64) -> u32)]
#[must_use]
pub const fn crc32(poly: CrcPoly, width: MemSize, crc: u32, value: u64) -> u32 {
    let poly = match poly {
        CrcPoly::Ieee => 0xEDB8_8320,
        CrcPoly::Castagnoli => 0x82F6_3B78,
    };
    // 32 ビットまでは CRC に重ねて一度に進め、64 ビットは下位と上位に分ける。
    match width {
        MemSize::B1 => crc_bits(poly, crc ^ (low32(value) & 0xFF), 8),
        MemSize::B2 => crc_bits(poly, crc ^ (low32(value) & 0xFFFF), 16),
        MemSize::B4 => crc_bits(poly, crc ^ low32(value), 32),
        MemSize::B8 => {
            let first = crc_bits(poly, crc ^ low32(value), 32);
            crc_bits(poly, first ^ low32(value.wrapping_shr(32)), 32)
        }
    }
}

/// 反転した CRC の割り算を `count` ビット進める。
///
/// # 契約
/// - 後: `state` を多項式 `poly` で `count` ビットだけ割り進めた余り
///
/// 篩型で絞らない: 余りはビットの並びで、どの値もありうる
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
const fn crc_bits(poly: u32, mut state: u32, count: u32) -> u32 {
    let mut left = count;
    while left > 0 {
        let out = state & 1;
        state = state.wrapping_shr(1) ^ (if out == 1 { poly } else { 0 });
        left = left.wrapping_sub(1);
    }
    state
}

/// 条件が成り立つか。
///
/// # 契約
/// - 後: フラグ `flags` の下で条件 `cond` が成り立てば `true` @kani(addition_flags_mean_what_the_comparisons_say)
#[must_use]
pub const fn holds(cond: Cond, flags: Nzcv) -> bool {
    match cond {
        Cond::Eq => flags.z,
        Cond::Ne => !flags.z,
        Cond::Hs => flags.c,
        Cond::Lo => !flags.c,
        Cond::Mi => flags.n,
        Cond::Pl => !flags.n,
        Cond::Vs => flags.v,
        Cond::Vc => !flags.v,
        Cond::Hi => flags.c && !flags.z,
        Cond::Ls => !flags.c || flags.z,
        Cond::Ge => flags.n == flags.v,
        Cond::Lt => flags.n != flags.v,
        Cond::Gt => !flags.z && flags.n == flags.v,
        Cond::Le => flags.z || flags.n != flags.v,
        Cond::Always => true,
    }
}

#[cfg(test)]
mod tests;
