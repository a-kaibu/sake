//! AES-NI の命令と PCLMULQDQ の計算 (状態に触れない)。
//!
//! 状態の 16 バイトは下から順に、列ごとに 4 バイトずつ並ぶ (番号 `r + 4c` が行 `r`、列 `c`)。計算は FIPS 197 の通りで、
//! S ボックスは GF(2^8) の逆元とアフィン変換から組み立てる。

use sake_num::{Absent, OrAbsent as _};

/// GF(2^8) の 2 倍 (法は x^8+x^4+x^3+x+1)。
const fn double(value: u8) -> u8 {
    (value << 1) ^ if value & 0x80 == 0 { 0 } else { 0x1B }
}

/// GF(2^8) の積。
const fn product(a: u8, b: u8) -> u8 {
    let (mut term, mut left, mut sum) = (a, b, 0);
    while left != 0 {
        if left & 1 != 0 {
            sum ^= term;
        }
        term = double(term);
        left >>= 1;
    }
    sum
}

/// GF(2^8) の逆元 (0 は 0)。254 乗。
const fn reciprocal(value: u8) -> u8 {
    let (mut result, mut base, mut exponent) = (1, value, 254u8);
    while exponent != 0 {
        if exponent & 1 != 0 {
            result = product(result, base);
        }
        base = product(base, base);
        exponent >>= 1;
    }
    result
}

/// S ボックス: 逆元のアフィン変換。
const fn substitute(value: u8) -> u8 {
    let inverse = reciprocal(value);
    inverse ^ inverse.rotate_left(1) ^ inverse.rotate_left(2) ^ inverse.rotate_left(3) ^ inverse.rotate_left(4) ^ 0x63
}

/// 逆の S ボックス: アフィン変換の逆の逆元。
const fn unsubstitute(value: u8) -> u8 {
    reciprocal(value.rotate_left(1) ^ value.rotate_left(3) ^ value.rotate_left(6) ^ 0x05)
}

/// 全ての値の S ボックス (`decrypting` なら逆) の表。
const fn table(decrypting: bool) -> [u8; 256] {
    let mut out = [0; 256];
    let mut rest: &mut [u8] = &mut out;
    let mut value = 0u8;
    while let [first, tail @ ..] = rest {
        *first = if decrypting { unsubstitute(value) } else { substitute(value) };
        rest = tail;
        value = value.wrapping_add(1);
    }
    out
}

const TABLES: ([u8; 256], [u8; 256]) = (table(false), table(true));

fn lookup(table: &[u8; 256], value: u8) -> u8 {
    table.get(usize::from(value)).copied().absent(Absent::PastEnd, 0)
}

/// 行 `r` を、暗号化なら左へ、復号なら右へ `r` 列回し、各バイトを `table` で置き換える。
fn shifted_and_substituted(state: u128, table: &[u8; 256], decrypting: bool) -> u128 {
    let bytes = state.to_le_bytes();
    let mut out = [0; 16];
    for (at, slot) in (0usize..).zip(&mut out) {
        let (row, column) = (at % 4, at / 4);
        let from = if decrypting { column.wrapping_add(4 - row) % 4 } else { column.wrapping_add(row) % 4 };
        *slot = lookup(table, bytes.get(row.wrapping_add(from.wrapping_mul(4))).copied().absent(Absent::PastEnd, 0));
    }
    u128::from_le_bytes(out)
}

/// 列ごとに、巡回行列 (一行目が `row`) を掛ける。
fn mixed(state: u128, row: [u8; 4]) -> u128 {
    let mut out = [0; 16];
    for (column, slot) in state.to_le_bytes().as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0) {
        for (shift, byte) in (0usize..).zip(slot.iter_mut()) {
            *byte = column.iter().enumerate().fold(0, |sum, (at, value)| sum ^ product(*value, row.get(at.wrapping_add(4 - shift) % 4).copied().absent(Absent::PastEnd, 0)));
        }
    }
    u128::from_le_bytes(out)
}

/// MixColumns の行列の一行目。
const MIX: [u8; 4] = [2, 3, 1, 1];
/// InvMixColumns の行列の一行目。
const UNMIX: [u8; 4] = [14, 11, 13, 9];

/// AES の一段。`decrypting` は逆の段、`last` は列を混ぜない最後の段。最後に鍵を足す。
///
/// # 契約
/// - 後: AESENC・AESENCLAST・AESDEC・AESDECLAST の結果 @test(random_instructions_match_the_cpu) @test(the_last_rounds_undo_each_other)
#[must_use]
pub(super) fn round(state: u128, key: u128, decrypting: bool, last: bool) -> u128 {
    let table = if decrypting { &TABLES.1 } else { &TABLES.0 };
    let shifted = shifted_and_substituted(state, table, decrypting);
    let mixed = match (last, decrypting) {
        (true, _) => shifted,
        (false, false) => mixed(shifted, MIX),
        (false, true) => mixed(shifted, UNMIX),
    };
    mixed ^ key
}

/// AESIMC: InvMixColumns。
///
/// # 契約
/// - 後: 各列に InvMixColumns を掛けた値 @test(random_instructions_match_the_cpu) @test(unmixing_undoes_mixing)
#[must_use]
pub(super) fn inverse_mix(state: u128) -> u128 {
    mixed(state, UNMIX)
}

/// AESKEYGENASSIST: 上の語二つ (32 ビットの番号 1 と 3) を S ボックスに通した値と、それを 8 ビット右へ回して `constant` を
/// 足した値を並べる。
///
/// # 契約
/// - 後: 番号 0 から順に S(x1)、回した S(x1)^定数、S(x3)、回した S(x3)^定数 @test(random_instructions_match_the_cpu) @test(key_assist_substitutes_two_words)
#[must_use]
pub(super) fn key_assist(source: u128, constant: u8) -> u128 {
    let bytes = source.to_le_bytes();
    let mut out = [0; 16];
    for (half, slot) in out.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let at = half.wrapping_mul(8).wrapping_add(4);
        let word = core::array::from_fn(|byte| lookup(&TABLES.0, bytes.get(at.wrapping_add(byte)).copied().absent(Absent::PastEnd, 0)));
        let rotated = u32::from_le_bytes(word).rotate_right(8) ^ u32::from(constant);
        let (low, high) = slot.split_at_mut(4);
        low.copy_from_slice(&word);
        high.copy_from_slice(&rotated.to_le_bytes());
    }
    u128::from_le_bytes(out)
}

/// PCLMULQDQ: 一つ目の半分 (`select` のビット 0) と二つ目の半分 (ビット 4) の、桁上がりの無い積。
///
/// # 契約
/// - 後: GF(2) の多項式の積 @test(random_instructions_match_the_cpu) @test(carryless_products_distribute_over_xor)
#[must_use]
pub(super) fn carryless_product(first: u128, second: u128, select: u8) -> u128 {
    let half = |value: u128, high: bool| if high { value >> 64 } else { value & u128::from(u64::MAX) };
    let (a, b) = (half(first, select & 1 != 0), half(second, select & 0x10 != 0));
    (0..64).filter(|bit| b >> bit & 1 != 0).fold(0, |sum, bit| sum ^ (a << bit))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{MIX, TABLES, carryless_product, inverse_mix, key_assist, lookup, mixed, round};

    #[test]
    fn the_substitution_box_matches_fips_197() {
        assert_eq!([0x00, 0x01, 0x53, 0xFF].map(|value| lookup(&TABLES.0, value)), [0x63, 0x7C, 0xED, 0x16]);
    }

    /// FIPS 197 の付録 B の一段目 (バイトは番地の順): 段の前の状態と次の段の鍵から、次の段の前の状態。
    #[test]
    fn one_round_matches_fips_197() {
        let bytes = |hex: u128| u128::from_le_bytes(hex.to_be_bytes());
        let state = bytes(0x193D_E3BE_A0F4_E22B_9AC6_8D2A_E9F8_4808);
        let key = bytes(0xA0FA_FE17_8854_2CB1_23A3_3939_2A6C_7605);
        assert_eq!(round(state, key, false, false), bytes(0xA49C_7FF2_689F_352B_6B5B_EA43_026A_5049));
    }

    proptest! {
        #[test]
        fn unmixing_undoes_mixing(state in any::<u128>()) {
            prop_assert_eq!(inverse_mix(mixed(state, MIX)), state);
        }

        #[test]
        fn the_last_rounds_undo_each_other(state in any::<u128>()) {
            prop_assert_eq!(round(round(state, 0, false, true), 0, true, true), state);
        }

        #[test]
        fn key_assist_substitutes_two_words(source in any::<u128>(), constant in any::<u8>()) {
            let words = key_assist(source, constant).to_le_bytes();
            let word = |at: usize| u32::from_le_bytes([words[at], words[at + 1], words[at + 2], words[at + 3]]);
            prop_assert_eq!(word(4), word(0).rotate_right(8) ^ u32::from(constant));
            prop_assert_eq!(word(12), word(8).rotate_right(8) ^ u32::from(constant));
        }

        #[test]
        fn carryless_products_distribute_over_xor(a in any::<u128>(), b in any::<u128>(), c in any::<u128>(), select in prop_oneof![Just(0u8), Just(1), Just(0x10), Just(0x11)]) {
            prop_assert_eq!(carryless_product(a, b ^ c, select), carryless_product(a, b, select) ^ carryless_product(a, c, select));
        }
    }
}
