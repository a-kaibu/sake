//! 暗号の命令を、標準 (FIPS 197 と FIPS 180-4) の例を最後まで命令の語で計算して確かめる。

use proptest::prelude::*;
use sake_arm64::crypto::{
    Factors, Three, Two, decrypt, encrypt, mix, polynomial_multiply, restore, sha1_rotate, sha1_schedule0, sha1_schedule1, sha256_schedule0,
    sha256_schedule1, substitute, unmix,
};
use sake_arm64::state::Vreg;

use crate::cases::Machine;

/// V0 = `d`、V1 = `n`、V2 = `m` で、V0・V1・V2 を使う語を一つ実行した後の V0。
fn run(word: u32, d: u128, n: u128, m: u128) -> u128 {
    let mut machine = Machine::start(word, 0);
    for (number, value) in [d, n, m].into_iter().enumerate() {
        machine.cpu.set_vector(Vreg::new(u8::try_from(number).unwrap()), value);
    }
    let (end, exit) = machine.step();
    assert_eq!(exit, Ok(()), "{word:08x}");
    end.cpu.vector(Vreg::new(0))
}

/// 二つ目の元が V1、三つ目が V2 の語。
const fn three(base: u32) -> u32 {
    base | 2 << 16 | 1 << 5
}

/// 元が V1 の語。
const fn two(base: u32) -> u32 {
    base | 1 << 5
}

fn words(value: u128) -> [u32; 4] {
    let bytes = value.to_le_bytes();
    let (words, _) = bytes.as_chunks::<4>();
    core::array::from_fn(|at| u32::from_le_bytes(words[at]))
}

fn pack(words: [u32; 4]) -> u128 {
    words.iter().rev().fold(0, |value, &word| value << 32 | u128::from(word))
}

fn add(a: u128, b: u128) -> u128 {
    let (a, b) = (words(a), words(b));
    pack(core::array::from_fn(|at| a[at].wrapping_add(b[at])))
}

/// "abc" を詰め物まで済ませた一つの塊の、四語ずつ。
const ABC: [[u32; 4]; 4] = [[0x6162_6380, 0, 0, 0], [0; 4], [0; 4], [0, 0, 0, 24]];

#[test]
fn sha1_of_abc_matches_fips_180() {
    let start = [0x6745_2301_u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut schedule = ABC.map(pack);
    let (mut hash, mut e) = (pack([start[0], start[1], start[2], start[3]]), u128::from(start[4]));
    for group in 0..20 {
        let (word, constant) = match group / 5 {
            0 => (0x5E00_0000, 0x5A82_7999),
            1 => (0x5E00_1000, 0x6ED9_EBA1),
            2 => (0x5E00_2000, 0x8F1B_BCDC),
            _ => (0x5E00_1000, 0xCA62_C1D6),
        };
        let with = add(schedule[0], pack([constant; 4]));
        let next_e = run(two(0x5E28_0800), 0, hash, 0);
        hash = run(three(word), hash, e, with);
        e = next_e;
        // SHA1SU0 と SHA1SU1 で、四語先の並びを作る。
        let partial = run(three(0x5E00_3000), schedule[0], schedule[1], schedule[2]);
        let fresh = run(two(0x5E28_1800), partial, schedule[3], 0);
        schedule = [schedule[1], schedule[2], schedule[3], fresh];
    }
    let [a, b, c, d] = words(hash);
    let digest = [a, b, c, d, words(e)[0]];
    let digest: Vec<u32> = digest.iter().zip(start).map(|(&value, start)| value.wrapping_add(start)).collect();
    assert_eq!(digest, [0xA999_3E36, 0x4706_816A, 0xBA3E_2571, 0x7850_C26C, 0x9CD0_D89D]);
}

/// SHA-256 の段の定数: 初めの 64 個の素数の立方根の小数部の、上の 32 ビット。
fn constants() -> Vec<u32> {
    let primes = (2_u64..).filter(|&n| (2..n).all(|d| !n.is_multiple_of(d))).take(64);
    // 立方根の小数部は、p * 2^96 の整数の立方根の下の 32 ビット。
    primes
        .map(|prime| {
            let target = u128::from(prime) << 96;
            let mut root = 0_u128;
            for bit in (0..40).rev() {
                let next = root | 1 << bit;
                if next.checked_pow(3).is_some_and(|cube| cube <= target) {
                    root = next;
                }
            }
            u32::try_from(root & 0xFFFF_FFFF).unwrap()
        })
        .collect()
}

#[test]
fn sha256_of_abc_matches_fips_180() {
    let start = [0x6A09_E667_u32, 0xBB67_AE85, 0x3C6E_F372, 0xA54F_F53A, 0x510E_527F, 0x9B05_688C, 0x1F83_D9AB, 0x5BE0_CD19];
    let initial = [pack([start[0], start[1], start[2], start[3]]), pack([start[4], start[5], start[6], start[7]])];
    let [mut low, mut high] = initial;
    let mut schedule = ABC.map(pack);
    for group in constants().chunks(4) {
        let with = add(schedule[0], pack([group[0], group[1], group[2], group[3]]));
        let next_low = run(three(0x5E00_4000), low, high, with);
        high = run(three(0x5E00_5000), high, low, with);
        low = next_low;
        let partial = run(two(0x5E28_2800), schedule[0], schedule[1], 0);
        let fresh = run(three(0x5E00_6000), partial, schedule[2], schedule[3]);
        schedule = [schedule[1], schedule[2], schedule[3], fresh];
    }
    let digest: Vec<u32> = [words(add(low, initial[0])), words(add(high, initial[1]))].concat();
    assert_eq!(digest, [0xBA78_16BF, 0x8F01_CFEA, 0x4141_40DE, 0x5DAE_2223, 0xB003_61A3, 0x9617_7A9C, 0xB410_FF61, 0xF200_15AD]);
}

#[test]
fn aes_matches_the_worked_example_of_fips_197() {
    // 付録 B の入力と鍵、1 段目の後の状態 (2 段目の始まり)。
    let block = |hex: u128| u128::from_le_bytes(hex.to_be_bytes());
    let input = block(0x3243_F6A8_885A_308D_3131_98A2_E037_0734);
    let key = block(0x2B7E_1516_28AE_D2A6_ABF7_1588_09CF_4F3C);
    let first = block(0xA0FA_FE17_8854_2CB1_23A3_3939_2A6C_7605);
    let second = block(0xA49C_7FF2_689F_352B_6B5B_EA43_026A_5049);
    let shuffled = run(two(0x4E28_4800), input, key, 0);
    assert_eq!(run(two(0x4E28_6800), 0, shuffled, 0) ^ first, second);
    assert_eq!(shuffled, encrypt(Two { d: input, n: key }));
}

proptest! {
    #[test]
    fn the_substitutions_undo_each_other(value: u8) {
        prop_assert_eq!(restore(substitute(value)), value);
        prop_assert_eq!(substitute(restore(value)), value);
    }

    /// AESD・AESIMC は AESE・AESMC を戻す。
    #[test]
    fn aes_decryption_undoes_encryption(state: u128, key: u128) {
        prop_assert_eq!(unmix(mix(state)), state);
        prop_assert_eq!(decrypt(Two { d: encrypt(Two { d: state, n: key }), n: 0 }), state ^ key);
        prop_assert_eq!(run(two(0x4E28_7800), 0, run(two(0x4E28_6800), 0, state, 0), 0), state);
        prop_assert_eq!(run(two(0x4E28_5800), encrypt(Two { d: state, n: key }), 0, 0), state ^ key);
    }

    #[test]
    fn the_carryless_product_is_linear(a: u64, b: u64, c: u64) {
        let times = |left, right| polynomial_multiply(Factors { left, right });
        prop_assert_eq!(times(a, b ^ c), times(a, b) ^ times(a, c));
        prop_assert_eq!(times(a, b), times(b, a));
        prop_assert_eq!(times(a, 1 << (c % 64)), u128::from(a) << (c % 64));
        // PMULL2 は上半分どうしの積。
        let high = run(three(0x4EE0_E000), 0, u128::from(a) << 64, u128::from(b) << 64);
        prop_assert_eq!(high, times(a, b));
        prop_assert_eq!(run(three(0x0EE0_E000), 0, u128::from(a), u128::from(b)), high);
    }

    /// 語の並びの命令は排他的論理和について線形で、読まない語は結果を変えない。
    #[test]
    fn the_schedules_read_the_words_they_name(a: u128, b: u128, c: u128, d: u128) {
        let mut turned = a;
        for _ in 0..16 {
            turned = sha1_rotate(turned);
        }
        prop_assert_eq!(turned, a & 0xFFFF_FFFF);
        prop_assert_eq!(sha1_schedule0(Three { d: a, n: b, m: c }) ^ c, sha1_schedule0(Three { d: a, n: b, m: 0 }));
        let first = |d, n| sha1_schedule1(Two { d, n });
        prop_assert_eq!(first(a ^ b, c ^ d), first(a, c) ^ first(b, d));
        // SHA256SU0 は二つ目の一番下の語だけを読み、SHA256SU1 は二つ目の一番下の語を読まない。
        prop_assert_eq!(sha256_schedule0(Two { d: a, n: b }), sha256_schedule0(Two { d: a, n: b & 0xFFFF_FFFF }));
        prop_assert_eq!(sha256_schedule1(Three { d: a, n: b, m: c }), sha256_schedule1(Three { d: a, n: b & !0xFFFF_FFFF, m: c }));
    }
}
