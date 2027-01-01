//! AES (FIPS 197) の置き換え・行の並べ替え・列の混ぜ合わせ。状態の i 番目のバイトは、レジスタの下から i 番目である。

use sake_num::{Absent, OrAbsent as _};

use super::{Two, pack, words};

/// GF(2^8) で x を掛ける (法の多項式は x^8 + x^4 + x^3 + x + 1)。
const fn double(value: u8) -> u8 {
    let shifted = value.wrapping_shl(1);
    if value >= 0x80 { shifted ^ 0x1B } else { shifted }
}

/// GF(2^8) の積。
const fn times(a: u8, b: u8) -> u8 {
    let (mut product, mut power, mut rest) = (0, a, b);
    while rest != 0 {
        if !rest.is_multiple_of(2) {
            product ^= power;
        }
        power = double(power);
        rest = rest.wrapping_shr(1);
    }
    product
}

/// GF(2^8) の逆数 (254 乗)。0 は 0。
const fn reciprocal(value: u8) -> u8 {
    let (mut inverse, mut power, mut exponent) = (1, value, 254_u8);
    while exponent != 0 {
        if !exponent.is_multiple_of(2) {
            inverse = times(inverse, power);
        }
        power = times(power, power);
        exponent = exponent.wrapping_shr(1);
    }
    inverse
}

/// 置き換え (SubBytes) の一つの値: 逆数を、仕様のアフィン変換に通す。
///
/// # 契約
/// - 後: FIPS 197 の S-box の値 @test(sake-arm64::arm64 crypto::the_substitutions_undo_each_other)
#[must_use]
pub const fn substitute(value: u8) -> u8 {
    let inverse = reciprocal(value);
    inverse ^ inverse.rotate_left(1) ^ inverse.rotate_left(2) ^ inverse.rotate_left(3) ^ inverse.rotate_left(4) ^ 0x63
}

/// 逆の置き換え (InvSubBytes) の一つの値: アフィン変換を戻してから、逆数を取る。
///
/// # 契約
/// - 後: [`substitute`] の逆 @test(sake-arm64::arm64 crypto::the_substitutions_undo_each_other)
#[must_use]
pub const fn restore(value: u8) -> u8 {
    reciprocal(value.rotate_left(1) ^ value.rotate_left(3) ^ value.rotate_left(6) ^ 0x05)
}

/// 0 から 255 のそれぞれを置き換えた表 (`backward` なら逆の置き換え)。参照実行器の 1 バイトが逆数の計算にならないようにする。
const fn table(backward: bool) -> [u8; 256] {
    let mut table = [0; 256];
    let (mut rest, mut value): (&mut [u8], u8) = (&mut table, 0);
    while let Some((slot, after)) = rest.split_first_mut() {
        *slot = if backward { restore(value) } else { substitute(value) };
        value = value.wrapping_add(1);
        rest = after;
    }
    table
}

/// 置き換えの表と、逆の表。
const TABLES: [[u8; 256]; 2] = [table(false), table(true)];

/// 状態の全てのバイトを `table` で置き換える。
fn replaced(state: [u8; 16], table: &[u8; 256]) -> u128 {
    u128::from_le_bytes(state.map(|byte| table.get(usize::from(byte)).copied().absent(Absent::PastEnd, 0)))
}

/// 行 r を左へ r バイト回す (ShiftRows)。状態は列ごとに 4 バイトずつ並ぶ。
const fn shift_rows(state: [u8; 16]) -> [u8; 16] {
    let [a0, a1, a2, a3, b0, b1, b2, b3, c0, c1, c2, c3, d0, d1, d2, d3] = state;
    [a0, b1, c2, d3, b0, c1, d2, a3, c0, d1, a2, b3, d0, a1, b2, c3]
}

/// 行 r を右へ r バイト回す (InvShiftRows)。
const fn unshift_rows(state: [u8; 16]) -> [u8; 16] {
    let [a0, a1, a2, a3, b0, b1, b2, b3, c0, c1, c2, c3, d0, d1, d2, d3] = state;
    [a0, d1, c2, b3, b0, a1, d2, c3, c0, b1, a2, d3, d0, c1, b2, a3]
}

/// 列 (4 バイト) の全てのバイトに `factor` を掛ける。
fn scaled(column: u32, factor: u8) -> u32 {
    u32::from_le_bytes(column.to_le_bytes().map(|byte| times(factor, byte)))
}

/// 各列に、最初の行が `factors` の巡回する行列を掛ける。
fn columns(value: u128, factors: [u8; 4]) -> u128 {
    let [f0, f1, f2, f3] = factors;
    let mixed = words(value).map(|column| {
        scaled(column, f0) ^ scaled(column.rotate_right(8), f1) ^ scaled(column.rotate_right(16), f2) ^ scaled(column.rotate_right(24), f3)
    });
    pack(mixed)
}

/// 鍵 `n` を状態 `d` に足して、行をずらし、置き換える (AESE)。
///
/// # 契約
/// - 後: ShiftRows と SubBytes を `d ^ n` に施した値 @test(sake-arm64::arm64 crypto::aes_matches_the_worked_example_of_fips_197)
#[must_use]
pub fn encrypt(registers: Two) -> u128 {
    let [forward, _] = &TABLES;
    replaced(shift_rows((registers.d ^ registers.n).to_le_bytes()), forward)
}

/// 鍵 `n` を状態 `d` に足して、逆に行をずらし、逆に置き換える (AESD)。
///
/// # 契約
/// - 後: InvShiftRows と InvSubBytes を `d ^ n` に施した値 @test(sake-arm64::arm64 crypto::aes_decryption_undoes_encryption)
#[must_use]
pub fn decrypt(registers: Two) -> u128 {
    let [_, backward] = &TABLES;
    replaced(unshift_rows((registers.d ^ registers.n).to_le_bytes()), backward)
}

/// 列を混ぜる (AESMC)。
///
/// # 契約
/// - 後: MixColumns @test(sake-arm64::arm64 crypto::aes_matches_the_worked_example_of_fips_197)
#[must_use]
pub fn mix(value: u128) -> u128 {
    columns(value, [2, 3, 1, 1])
}

/// 列を混ぜるのを戻す (AESIMC)。
///
/// # 契約
/// - 後: InvMixColumns @test(sake-arm64::arm64 crypto::aes_decryption_undoes_encryption)
#[must_use]
pub fn unmix(value: u128) -> u128 {
    columns(value, [14, 11, 13, 9])
}
