//! SSE2 の 128 ビットの整数の演算・詰め込み・即値のシフトと、二つの XMM の間の変換の差分試験。整数の命令は必ず module の中で
//! 計算し、変換は例外のフラグを変えうる入力だけ命令の前の状態で参照実行器へ抜ける。

use sake_harness::{SSE_CONVERSIONS, SSE_INTEGER};

use super::compare::{FORMS, MXCSRS, matches};
use super::harness::{direct, eager};

/// 命令一つの周: XMM2 に一つ目を写して計算し、結果の欄を整数へ移す。
///
/// # 契約
/// - 後: movaps xmm2, xmm0; 命令 xmm2, 二つ目 (XMM0 自身の形は XMM2 自身); movd ecx, xmm2
fn computed(prefix: u8, opcode: u8, form: u8) -> Vec<u8> {
    let modrm = if form == 0xC0 { 0xD2 } else { form | (2 << 3) };
    let mut code = vec![0x0F, 0x28, 0xD0];
    if prefix != 0 {
        code.push(prefix);
    }
    code.extend([0x0F, opcode, modrm, 0x66, 0x0F, 0x7E, 0xD1]);
    code
}

/// `code` が参照実行器と等しく、module の中に留まることを確かめる。
///
/// # 契約
/// - 後: 参照実行器と等しく、最適化の段で走り、module から抜けない (違えば落ちる)
fn stays(code: &[u8], data: u128, xmm: [u128; 2], mxcsr: u32) {
    let stats = matches(code, data, xmm, mxcsr, direct).stats();
    assert!(stats.optimized_steps > 80 && stats.fallbacks.inside == 0, "{code:02x?} {data:#x} {xmm:x?} {mxcsr:#x}: {stats:?}");
}

/// 欄の幅ごとの境の値 (0、1、符号の境、全てのビット) を並べた値と、欄ごとに違う値。
const VALUES: [u128; 7] = [
    0,
    u128::MAX,
    0x8000_7FFF_8000_7FFF_0001_FFFF_7FFF_8000,
    0x8000_0000_7FFF_FFFF_FFFF_FFFF_0000_0001,
    0x807F_FF01_00FE_8180_7F80_01FF_FE00_8081,
    0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210,
    0x8000_8000_8000_8000_8000_8000_8000_8000,
];

/// 欄ごとの整数の演算・並べ替え・詰め込みと即値のシフトの全ては、境の値の全ての組と全てのオペランドの形で参照実行器と等しく、
/// 例外を一つも隠さない MXCSR でも module の中に留まる。
#[test]
fn every_integer_instruction_stays_in_the_module() {
    for opcode in SSE_INTEGER {
        for form in FORMS {
            let code = computed(0x66, opcode, form);
            for a in VALUES {
                for b in VALUES {
                    stays(&code, b, [a, b], 0);
                }
            }
        }
    }
    for (opcode, number) in [(0x71u8, 2u8), (0x71, 4), (0x71, 6), (0x72, 2), (0x72, 4), (0x72, 6), (0x73, 2), (0x73, 6)] {
        for count in [0u8, 1, 15, 16, 17, 31, 32, 33, 63, 64, 255] {
            // movaps xmm2, xmm0; シフト xmm2, count; movd ecx, xmm2
            let code = [0x0F, 0x28, 0xD0, 0x66, 0x0F, opcode, 0xC2 | (number << 3), count, 0x66, 0x0F, 0x7E, 0xD1];
            for value in VALUES {
                stays(&code, 0, [value, 0], 0);
            }
        }
    }
}

/// 画像を重ねる周 (バイトを 16 ビットへ広げ、掛け、飽和で足し、ずらし、詰める) は参照実行器と等しく、module の中に留まる。
#[test]
fn an_alpha_blend_stays_in_the_module() {
    let code = [
        0xF3, 0x0F, 0x6F, 0x13, // movdqu xmm2, [ebx]
        0x66, 0x0F, 0xEF, 0xDB, // pxor xmm3, xmm3
        0x66, 0x0F, 0x6F, 0xE2, // movdqa xmm4, xmm2
        0x66, 0x0F, 0x60, 0xD3, // punpcklbw xmm2, xmm3
        0x66, 0x0F, 0x68, 0xE3, // punpckhbw xmm4, xmm3
        0x66, 0x0F, 0xD5, 0xD0, // pmullw xmm2, xmm0
        0x66, 0x0F, 0xD5, 0xE0, // pmullw xmm4, xmm0
        0x66, 0x0F, 0xDD, 0xD1, // paddusw xmm2, xmm1
        0x66, 0x0F, 0xDD, 0xE1, // paddusw xmm4, xmm1
        0x66, 0x0F, 0x71, 0xD2, 0x08, // psrlw xmm2, 8
        0x66, 0x0F, 0x71, 0xD4, 0x08, // psrlw xmm4, 8
        0x66, 0x0F, 0x67, 0xD4, // packuswb xmm2, xmm4
        0xF3, 0x0F, 0x7F, 0x13, // movdqu [ebx], xmm2
    ];
    let words = |word: u128| (0..8).fold(0u128, |all, _| (all << 16) | word);
    for data in VALUES {
        for (alpha, bias) in [(0u128, 0u128), (1, 0x80), (0x80, 0x7F80), (0xFF, 0xFFFF), (0x100, 0xFF00)] {
            stays(&code, data, [words(alpha), words(bias)], 0x1F80);
        }
    }
}

/// 変換の入力の精度。
#[derive(Clone, Copy)]
enum Input {
    /// 32 ビットの整数。
    Ints,
    /// 単精度。
    Singles,
    /// 倍精度。
    Doubles,
}

/// 変換の命令 (接頭辞、2 バイト目) の入力の精度。
///
/// # 契約
/// - 後: 5A は接頭辞で精度が決まり、5B は接頭辞が無ければ整数、E6 は F3 なら整数
const fn input((prefix, opcode): (u8, u8)) -> Input {
    match (prefix, opcode) {
        (0, 0x5B) | (0xF3, 0xE6) => Input::Ints,
        (0 | 0xF3, _) | (_, 0x5B) => Input::Singles,
        _ => Input::Doubles,
    }
}

/// 倍精度の値 `a`・`b` を入力の精度の欄に並べた値 (四つの欄なら a・b・b・a)。
///
/// # 契約
/// - 後: 整数と単精度は四つの欄、倍精度は二つの欄
fn laid(input: Input, a: u64, b: u64) -> u128 {
    match input {
        Input::Doubles => u128::from(a) | (u128::from(b) << 64),
        Input::Ints | Input::Singles => {
            let [a, b] = [a, b].map(|bits| u128::from(bits & 0xFFFF_FFFF));
            a | (b << 32) | (b << 64) | (a << 96)
        }
    }
}

/// 入力の精度ごとの特別な値: 0、非正規化数、最小の正規化数とその前後、変換の先の範囲の境とその隣、無限大、二種の NaN。
///
/// # 契約
/// - 後: 入力の精度のビットの並び
fn special(input: Input) -> Vec<u64> {
    let doubles = |values: &[f64]| values.iter().map(|value| value.to_bits()).collect::<Vec<_>>();
    let singles = |values: &[f32]| values.iter().map(|value| u64::from(value.to_bits())).collect::<Vec<_>>();
    let edge = f64::from(f32::MIN_POSITIVE);
    match input {
        Input::Ints => vec![0, 1, 0xFFFF_FFFF, 0x7FFF_FFFF, 0x8000_0000, 0x0100_0001, 0x7FFF_FF80],
        Input::Singles => {
            let mut all = singles(&[0.0, -0.0, 1.5, 2.5, -0.5, 2_147_483_648.0, -2_147_483_648.0, 2_147_483_520.0, f32::MIN_POSITIVE, f32::MIN_POSITIVE / 4.0, f32::MAX, f32::INFINITY, f32::NAN]);
            all.push(0x7F80_0001);
            all
        }
        Input::Doubles => {
            let mut all = doubles(&[
                0.0, -0.0, 1.5, 0.1, 2_147_483_647.0, 2_147_483_647.5, 2_147_483_648.0, -2_147_483_648.0, -2_147_483_648.5, -2_147_483_649.0, edge, edge * (1.0 - f64::EPSILON), edge / 4.0, 1e-300, f64::MIN_POSITIVE / 4.0,
                f32::MAX.into(), 3.402_823_567e38, 1e300, f64::INFINITY, f64::NAN,
            ]);
            all.push(0x7FF0_0000_0000_0001);
            all
        }
    }
}

/// 全ての変換は、非正規化数・NaN・範囲の境を含む全ての値の組と MXCSR で参照実行器と等しい (例外を隠していなければ #XM で止まる
/// ところまで)。
#[test]
fn conversions_run_the_same_as_the_reference_on_special_values() {
    for conversion in SSE_CONVERSIONS {
        let input = input(conversion);
        for (round, form) in FORMS.into_iter().enumerate() {
            let code = computed(conversion.0, conversion.1, form);
            for (i, a) in special(input).into_iter().enumerate() {
                for (j, b) in special(input).into_iter().enumerate() {
                    let mxcsr = MXCSRS[i.wrapping_add(j).wrapping_add(round) % MXCSRS.len()];
                    let value = laid(input, a, b);
                    matches(&code, value, [value, value], mxcsr, eager);
                    // 速い道を通る MXCSR では、全ての組を試す。
                    matches(&code, value, [value, value], 0x1FA0, direct);
                }
            }
        }
    }
}

/// 範囲の中の正規化数・0・整数の変換は、既定の MXCSR で module の中に留まり、参照実行器と等しい。
#[test]
fn conversions_of_plain_values_stay_in_the_module() {
    for conversion in SSE_CONVERSIONS {
        let input = input(conversion);
        let plain: Vec<u64> = match input {
            Input::Ints => special(input),
            Input::Singles => [0.0f32, -0.0, 1.5, 2.5, -0.5, 1e9, f32::MIN_POSITIVE].map(|value| u64::from(value.to_bits())).to_vec(),
            Input::Doubles => [0.0f64, -0.0, 1.5, 2.5, -0.1, 1e9, 2_147_483_647.0, -2_147_483_648.0].map(f64::to_bits).to_vec(),
        };
        for form in FORMS {
            let code = computed(conversion.0, conversion.1, form);
            for a in &plain {
                for b in &plain {
                    let value = laid(input, *a, *b);
                    stays(&code, value, [value, value], 0x1FA0);
                }
            }
        }
    }
}

/// 最小の正規化数より小さい値を、丸めて最小の正規化数にした結果は UE を立てる: 指数の範囲を限らずに丸めれば小さすぎる積と、倍精度から
/// 単精度への変換。FTZ が無く PE の立った MXCSR (速い道を通る) で参照実行器と等しい。
#[test]
fn a_result_rounded_up_to_the_smallest_normal_raises_underflow() {
    let double = [f64::MIN_POSITIVE, 1.0 - f64::EPSILON / 2.0].map(f64::to_bits);
    let single = [f32::MIN_POSITIVE, 1.0 - f32::EPSILON / 2.0].map(|value| u64::from(value.to_bits()));
    let narrowed = (f64::from(f32::MIN_POSITIVE) * (1.0 - f64::EPSILON / 2.0)).to_bits();
    let cases = [
        (0xF2, 0x59, laid(Input::Doubles, double[0], double[0]), laid(Input::Doubles, double[1], double[1])),
        (0x66, 0x59, laid(Input::Doubles, double[0], double[0]), laid(Input::Doubles, double[1], double[1])),
        (0xF3, 0x59, laid(Input::Singles, single[0], single[0]), laid(Input::Singles, single[1], single[1])),
        (0, 0x59, laid(Input::Singles, single[0], single[0]), laid(Input::Singles, single[1], single[1])),
        (0xF2, 0x5A, 0, laid(Input::Doubles, narrowed, narrowed)),
        (0x66, 0x5A, 0, laid(Input::Doubles, narrowed, narrowed)),
    ];
    for (prefix, opcode, a, b) in cases {
        let code = computed(prefix, opcode, 0xC1);
        let stats = matches(&code, 0, [a, b], 0x1FA0, direct).stats();
        assert!(stats.fallbacks.inside > 0, "{prefix:#x} {opcode:#x}: 参照実行器へ抜けていない: {stats:?}");
    }
}
