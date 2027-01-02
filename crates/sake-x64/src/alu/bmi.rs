//! BMI1・BMI2・LZCNT の計算。値は幅の下のビットだけを使い、結果の幅より上は 0。フラグは Intel SDM の定める状態だけを決め、
//! 定めないビットは未定義として返す。

use sake_cpu::alu::Update;
use sake_cpu::{Flags, Masked};
use sake_isa::Operands;

use super::{join, split, when, wide};
use crate::state::Width;

/// SF・ZF・CF を決め、OF は 0、`undefined` は定めない。
const fn flags(width: Width, result: u64, carry: bool, undefined: u32) -> Update {
    let value = when(result == 0, Flags::ZF) | when(result & width.sign() != 0, Flags::SF) | when(carry, Flags::CF);
    Update::new(Masked { mask: Flags::STATUS, value }, undefined)
}

/// AF と PF (ANDN・BLS*・BZHI が定めないビット)。
const LOW_UNDEFINED: u32 = Flags::AF | Flags::PF;

/// ANDN: `first` のビットを反転して `second` と AND を取る。
///
/// # 契約
/// - 後: 幅の値の `!first & second`、SF・ZF (CF・OF は 0) @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn and_not(width: Width, operands: Operands<u64>) -> (u64, Update) {
    let Operands { a: first, b: second } = operands;
    let result = !first & second & width.mask();
    (result, flags(width, result, false, LOW_UNDEFINED))
}

/// BLSR: 一番下の立ったビットを落とす。
///
/// # 契約
/// - 後: `a & (a - 1)`、CF は `a` が 0 か @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn reset_lowest(width: Width, a: u64) -> (u64, Update) {
    let a = a & width.mask();
    let result = a & a.wrapping_sub(1);
    (result, flags(width, result, a == 0, LOW_UNDEFINED))
}

/// BLSMSK: 一番下の立ったビットまでを全て立てる。
///
/// # 契約
/// - 後: `a ^ (a - 1)` を幅で切った値、ZF は 0、CF は `a` が 0 か @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn mask_through_lowest(width: Width, a: u64) -> (u64, Update) {
    let a = a & width.mask();
    let result = (a ^ a.wrapping_sub(1)) & width.mask();
    (result, flags(width, result, a == 0, LOW_UNDEFINED))
}

/// BLSI: 一番下の立ったビットだけを残す。
///
/// # 契約
/// - 後: `a & -a`、CF は `a` が 0 でないか @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn isolate_lowest(width: Width, a: u64) -> (u64, Update) {
    let a = a & width.mask();
    let result = a.isolate_lowest_one();
    (result, flags(width, result, a != 0, LOW_UNDEFINED))
}

/// BZHI: 番号 `index` の下 8 ビットより上のビットを落とす。番号が幅以上なら変えず、CF が立つ。
///
/// # 契約
/// - 後: 下の `index & 0xFF` ビット (幅以上なら全て) と、番号が幅以上かの CF @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn zero_high(width: Width, operands: Operands<u64>) -> (u64, Update) {
    let Operands { a, b: index } = operands;
    let a = a & width.mask();
    let at = index & 0xFF;
    let bits = wide(width.bits());
    let result = if at >= bits { a } else { a & !(u64::MAX << at) };
    (result, flags(width, result, at >= bits, LOW_UNDEFINED))
}

/// BEXTR: `control` の下 8 ビットの番号から、次の 8 ビットの長さのビット列を取り出す。
///
/// # 契約
/// - 後: 取り出した値。ZF だけを決め、CF・OF は 0、AF・SF・PF は定めない @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn extract(width: Width, operands: Operands<u64>) -> (u64, Update) {
    let Operands { a, b: control } = operands;
    let a = a & width.mask();
    let start = control & 0xFF;
    let length = control >> 8 & 0xFF;
    let shifted = if start >= 64 { 0 } else { a >> start };
    let result = if length >= 64 { shifted } else { shifted & !(u64::MAX << length) };
    let update = Update::new(Masked { mask: Flags::STATUS, value: when(result == 0, Flags::ZF) }, Flags::AF | Flags::SF | Flags::PF);
    (result, update)
}

/// PDEP: `a` の下のビットを、`mask` の立った位置へ順に置く。
///
/// # 契約
/// - 後: `mask` の k 番目の立ったビットの位置に `a` のビット k、他は 0 @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn deposit(width: Width, operands: Operands<u64>) -> u64 {
    let Operands { a, b: mask } = operands;
    let mut rest = mask & width.mask();
    let mut source = a;
    let mut result = 0;
    while rest != 0 {
        let lowest = rest.isolate_lowest_one();
        if source & 1 != 0 {
            result |= lowest;
        }
        source >>= 1;
        rest &= rest.wrapping_sub(1);
    }
    result
}

/// PEXT: `mask` の立った位置の `a` のビットを、下へ詰める。
///
/// # 契約
/// - 後: 結果のビット k は、`mask` の k 番目の立ったビットの位置の `a` のビット @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn gather(width: Width, operands: Operands<u64>) -> u64 {
    let Operands { a, b: mask } = operands;
    let mut rest = mask & width.mask();
    let mut into = 1;
    let mut result = 0;
    while rest != 0 {
        let lowest = rest.isolate_lowest_one();
        if a & lowest != 0 {
            result |= into;
        }
        into <<= 1;
        rest &= rest.wrapping_sub(1);
    }
    result
}

/// TZCNT と LZCNT: 下か上から続く 0 のビットの数。全て 0 なら幅。
///
/// # 契約
/// - 後: 0 の数。CF は `a` が 0 か、ZF は数が 0 か、他の状態は定めない @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn zeros(leading: bool, width: Width, a: u64) -> (u64, Update) {
    let a = a & width.mask();
    let bits = width.bits();
    let count = if a == 0 {
        bits
    } else if leading {
        a.leading_zeros().wrapping_sub(64_u32.wrapping_sub(bits))
    } else {
        a.trailing_zeros()
    };
    let value = when(a == 0, Flags::CF) | when(count == 0, Flags::ZF);
    (wide(count), Update::new(Masked { mask: Flags::STATUS, value }, Flags::OF | Flags::SF | Flags::AF | Flags::PF))
}

/// SHLX: 回数は幅の下のビット (32 なら 5、64 なら 6 ビット) だけを使う。
///
/// # 契約
/// - 後: 幅の値を回数だけ左へ @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn shift_left(width: Width, operands: Operands<u64>) -> u64 {
    let Operands { a, b: count } = operands;
    (a << (count & wide(width.bits().wrapping_sub(1)))) & width.mask()
}

/// SHRX。
///
/// # 契約
/// - 後: 幅の値を回数だけ右へ (上は 0) @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn shift_right(width: Width, operands: Operands<u64>) -> u64 {
    let Operands { a, b: count } = operands;
    (a & width.mask()) >> (count & wide(width.bits().wrapping_sub(1)))
}

/// SARX。
///
/// # 契約
/// - 後: 幅の値を符号を保って回数だけ右へ @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn shift_arithmetic(width: Width, operands: Operands<u64>) -> u64 {
    let Operands { a, b: count } = operands;
    let signed = width.sign_extend(a).cast_signed();
    (signed >> (count & wide(width.bits().wrapping_sub(1)))).cast_unsigned() & width.mask()
}

/// RORX: 回数は幅の下のビットだけを使う。
///
/// # 契約
/// - 後: 幅の値を回数だけ右へ回す @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn rotate_right(width: Width, a: u64, count: u8) -> u64 {
    let a = a & width.mask();
    let bits = width.bits();
    let by = u32::from_le_bytes([count, 0, 0, 0]) & bits.wrapping_sub(1);
    if by == 0 { a } else { ((a >> by) | (a << bits.wrapping_sub(by))) & width.mask() }
}

/// MULX の符号なしの積 (上、下)。
///
/// # 契約
/// - 後: 幅の値どうしの積の上と下 @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn multiply(width: Width, operands: Operands<u64>) -> (u64, u64) {
    let Operands { a, b } = operands;
    let product = split(join(a & width.mask(), 0).wrapping_mul(join(b & width.mask(), 0)));
    if matches!(width, Width::W64) { (product.high, product.low) } else { (product.low >> 32, product.low & 0xFFFF_FFFF) }
}

/// CRC-32C (Castagnoli、生成多項式 0x11EDC6F41) のビットを反転した形。
const CASTAGNOLI: u32 = 0x82F6_3B78;

/// CRC32: `seed` に、幅の値の下のバイトから順に足した CRC。前後の反転はしない。
///
/// # 契約
/// - 後: 値のバイトを GF(2) の多項式の割り算で畳んだ余り @test(bit_manipulation_matches_the_definitions)
#[must_use]
pub const fn crc32c(width: Width, seed: u32, value: u64) -> u32 {
    let mut crc = seed;
    let mut rest = value;
    let mut left = width.bytes();
    while left > 0 {
        let [byte, ..] = rest.to_le_bytes();
        crc ^= u32::from_le_bytes([byte, 0, 0, 0]);
        let mut bit = 0_u8;
        while bit < 8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { CASTAGNOLI } else { 0 };
            bit = bit.wrapping_add(1);
        }
        rest >>= 8;
        left = left.wrapping_sub(1);
    }
    crc
}
