//! 80 ビットの形の x87 の四則のうち module の中で計算する道が、参照実行器と全ビット同じになること。

use super::super::harness::{Jit, direct, same_for};
use super::super::x87::entry;

/// 仮数と符号・指数から 80 ビットの値を作る。
fn extended(mantissa: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0u8; 10];
    bytes[..8].copy_from_slice(&mantissa.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

/// `x` と `y` を積み、`operation` (ST(1) と ST(0) の演算) を施して状態語と結果を書く命令列を、参照実行器と比べる。
fn same_binary(translator: &mut Jit, operation: u8, x: [u8; 10], y: [u8; 10]) {
    // fld tbyte [esp-16]; fld tbyte [esp-32]; 演算 st1,st0; fnstsw ax; fstp tbyte [esp-48]
    let body = [0xDB, 0x6C, 0x24, 0xF0, 0xDB, 0x6C, 0x24, 0xE0, 0xDE, operation, 0xDF, 0xE0, 0xDB, 0x7C, 0x24, 0xD0];
    let (ram, cpu) = entry(&body, &[(16, &x), (32, &y)], &[], 0x037F, 0);
    same_for(translator, &ram, cpu, None, 100);
}

/// 64 ビットの精度で、`operation` (ST(1) と ST(0) の演算) が、丸めの端・指数の両端・非正規化数を含むどの値でも参照実行器と
/// 同じになる。指数の近い組も多く作り、足し算の桁の寄せと打ち消しを通す。
fn extended_binary_matches_the_reference(operation: u8, seed: u64) {
    let mantissas: [u64; 9] = [1 << 63, (1 << 63) | 1, u64::MAX, u64::MAX - 1, 0xC000_0000_0000_0000, 0xAAAA_AAAA_AAAA_AAAB, 0x8000_0000_FFFF_FFFF, 0x4000_0000_0000_0000, 0];
    let exponents: [u16; 7] = [0, 1, 0x2000, 0x3FFF, 0x5FFF, 0x7FFE, 0x7FFF];
    let mut rng = sake_harness::Rng::new(seed);
    let value = |rng: &mut sake_harness::Rng| {
        let mask = if rng.below(2) == 0 { 0x1FF } else { 0x3 };
        let mantissa = match rng.below(2) {
            0 => rng.pick(&mantissas).unwrap_or(0),
            _ => rng.next() | 1 << 63,
        };
        let exponent = match rng.below(2) {
            0 => rng.pick(&exponents).unwrap_or(0),
            _ => 0x3F00u16.wrapping_add(rng.half() & mask),
        };
        extended(mantissa, exponent | (rng.half() & 0x8000))
    };
    let mut translator = direct();
    for _ in 0..4000 {
        let (x, y) = (value(&mut rng), value(&mut rng));
        // 半分は、仮数が近く符号の違う組 (打ち消し)。
        let mut near = x;
        near[0] ^= rng.byte() & 7;
        near[9] ^= 0x80;
        let y = if rng.below(4) == 0 { near } else { y };
        same_binary(&mut translator, operation, x, y);
    }
}

#[test]
fn extended_products_match_the_reference() {
    extended_binary_matches_the_reference(0xC9, 7);
}

#[test]
fn extended_products_round_up_at_the_exponent_ends() {
    // 積が 2 の冪のすぐ下で、切り上げると仮数があふれる組。丸める前の指数が非正規化数の所・正規化数・無限大の手前。
    let mut translator = direct();
    for (x, y) in [(1u16, 0x3FFEu16), (0x3FFF, 0x3FFF), (0x7FFE, 0x3FFF), (0x7FFD, 0x3FFF)] {
        // FMULP。
        same_binary(&mut translator, 0xC9, extended(0x8813_E268_C386_BBC4, x), extended(0xF0CD_BBC9_3630_35A2, y));
    }
}

#[test]
fn extended_sums_match_the_reference() {
    // FADDP・FSUBP・FSUBRP。
    for (operation, seed) in [(0xC1, 11), (0xE9, 13), (0xE1, 17)] {
        extended_binary_matches_the_reference(operation, seed);
    }
}

#[test]
fn extended_sums_round_across_every_alignment_distance() {
    // 寄せる桁の数の端 (0・1・63・64・65・127・128) と、丸めがちょうど半分になる仮数。1.0 から引くと一桁左へ寄るので、
    // 落ちたビットが半分かどうかを決める。
    let mantissas = [1u64 << 63, (1 << 63) | 1, (1 << 63) | 2, (1 << 63) | 3, 0xC000_0000_0000_0000, 0xC000_0000_0000_0001, u64::MAX];
    // FADDP・FSUBP。命令のバイトが違うので、統括は演算ごとに作り直す。
    for operation in [0xC1, 0xE9] {
        let mut translator = direct();
        for distance in [0u16, 1, 2, 63, 64, 65, 66, 127, 128, 129] {
            for x in mantissas {
                for y in mantissas {
                    for sign in [0u16, 0x8000] {
                        same_binary(&mut translator, operation, extended(x, 0x4100), extended(y, 0x4100u16.wrapping_sub(distance) | sign));
                    }
                }
            }
        }
    }
}
