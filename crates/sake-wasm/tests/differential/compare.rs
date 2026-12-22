//! SSE の比較 (CMPPS・CMPPD・CMPSS・CMPSD、COMISS・COMISD・UCOMISS・UCOMISD) と、量を XMM かメモリから読むシフト
//! (PSLLQ・PSRLQ …) の差分試験。比較は、入力が非正規化数でも NaN でもなければ MXCSR に依らず module の中で計算し、
//! そうでなければ命令の前の状態で参照実行器へ抜ける。シフトは必ず module の中で計算する。

use super::harness::{CODE, DATA, Jit, Ram, direct, eager, same_for};

/// 16 バイトに揃ったデータの置き場 (EBX が指す)。
pub(super) const SLOT: u32 = DATA + 0x100;

/// PE の立った既定、PE の無い既定、0 への丸め、FTZ と DAZ、何も隠さない制御。
pub(super) const MXCSRS: [u32; 5] = [0x1FA0, 0x1F80, 0x7F80, 0x9FC0, 0x0000];

/// 比べる値: 正規化数・±0・無限大の組はどれも例外が起きない。
const PLAIN: [f32; 7] = [1.5, -2.25, 0.0, -0.0, f32::INFINITY, f32::NEG_INFINITY, f32::MAX];

/// 二つの値を同じ精度の欄に並べた 128 ビットの値 (下位の欄が `low`、残りの欄が `high`)。
///
/// # 契約
/// - 後: `double` なら倍精度二つ、でなければ単精度四つのビットの並び
fn lanes(double: bool, low: f32, high: f32) -> u128 {
    if double {
        return u128::from(f64::from(low).to_bits()) | (u128::from(f64::from(high).to_bits()) << 64);
    }
    let [low, high] = [low, high].map(|value| u128::from(value.to_bits()));
    low | (high << 32) | (high << 64) | (low << 96)
}

/// `code` と先頭への分岐の周を CODE に、`data` を [`SLOT`] に置き、XMM0 と XMM1 と MXCSR から二度、参照実行器と
/// `make` の統括で走らせて等しいことを確かめ、統括を返す。
///
/// # 契約
/// - 後: 参照実行器と止まり方・CPU・メモリが等しい (違えば落ちる)
pub(super) fn matches(code: &[u8], data: u128, xmm: [u128; 2], mxcsr: u32, make: fn() -> Jit) -> Jit {
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    let back = u8::try_from(code.len().checked_add(2).unwrap()).unwrap().wrapping_neg();
    ram.bytes[code.len()..code.len().checked_add(2).unwrap()].copy_from_slice(&[0xEB, back]);
    let at = usize::try_from(SLOT - CODE).unwrap();
    ram.bytes[at..at.checked_add(16).unwrap()].copy_from_slice(&data.to_le_bytes());
    let cpu = super::packed::start(xmm, mxcsr);
    let mut translator = make();
    for _ in 0..2 {
        same_for(&mut translator, &ram, cpu, None, 60);
    }
    translator
}

/// 二つ目のオペランドの形ごとの ModRM: XMM1、XMM0 自身、\[EBX\]。
pub(super) const FORMS: [u8; 3] = [0xC1, 0xC0, 0x03];

/// 比較の命令の、接頭辞と 2 バイト目と即値、比べる値が倍精度か。
///
/// # 契約
/// - 後: CMP の四つの欄の並びと八つの述語、COMIS・UCOMIS の二つの精度の全て
fn comparisons() -> Vec<(Option<u8>, u8, Option<u8>, bool)> {
    let mut all = Vec::new();
    for (prefix, double) in [(None, false), (Some(0x66), true), (Some(0xF3), false), (Some(0xF2), true)] {
        all.extend((0u8..8).map(|predicate| (prefix, 0xC2, Some(predicate), double)));
    }
    for (prefix, double) in [(None, false), (Some(0x66), true)] {
        all.extend([0x2E, 0x2F].map(|opcode| (prefix, opcode, None, double)));
    }
    all
}

/// 比較の命令一つと、結果を見る命令 (LAHF か MOVD で欄を整数へ移す) の周。XMM0 はマスクで壊れるので、毎周 XMM2 へ写してから比べる。
///
/// # 契約
/// - 後: movaps xmm2, xmm0; 比較 xmm2, 二つ目 (XMM0 自身の形は XMM2 自身); lahf; movd ecx, xmm2
fn compared((prefix, opcode, imm, _): (Option<u8>, u8, Option<u8>, bool), form: u8) -> Vec<u8> {
    let modrm = if form == 0xC0 { 0xD2 } else { form | (2 << 3) };
    let mut code = vec![0x0F, 0x28, 0xD0];
    code.extend(prefix);
    code.extend([0x0F, opcode, modrm]);
    code.extend(imm);
    code.extend([0x9F, 0x66, 0x0F, 0x7E, 0xD1]);
    code
}

/// 全ての比較は、非正規化数・NaN・信号を出す NaN を含む全ての値の組と MXCSR で参照実行器と等しい (例外を隠していなければ #XM で
/// 止まるところまで)。
#[test]
fn comparisons_run_the_same_as_the_reference_on_special_values() {
    let doubles = [1.5, -2.25, 0.0, -0.0, f64::INFINITY, f64::NAN, f64::from_bits(0x7FF0_0000_0000_0001), f64::MIN_POSITIVE / 4.0, f64::MIN_POSITIVE];
    let singles = [1.5, -2.25, 0.0, -0.0, f32::INFINITY, f32::NAN, f32::from_bits(0x7F80_0001), f32::MIN_POSITIVE / 4.0, f32::MIN_POSITIVE];
    let value = |double: bool, low: usize, high: usize| {
        if double {
            u128::from(doubles[low].to_bits()) | (u128::from(doubles[high].to_bits()) << 64)
        } else {
            let [low, high] = [low, high].map(|at| u128::from(singles[at].to_bits()));
            low | (high << 32) | (high << 64) | (low << 96)
        }
    };
    for comparison in comparisons() {
        for (round, form) in FORMS.into_iter().enumerate() {
            let code = compared(comparison, form);
            for a in 0..doubles.len() {
                for b in 0..doubles.len() {
                    // 上の欄にはたいてい正規化数、ときどき同じ特別な値を置く。
                    let high = if a == b { a } else { 0 };
                    let mxcsr = MXCSRS[a.wrapping_add(b).wrapping_add(round) % MXCSRS.len()];
                    let (x, y) = (value(comparison.3, a, high), value(comparison.3, b, high));
                    matches(&code, y, [x, y], mxcsr, eager);
                }
            }
        }
    }
}

/// 例外の起きない比較は、PE の無い MXCSR でも、どの丸め・隠しの制御でも、全てのオペランドの形で module の中に留まる。
/// 量を XMM・メモリから読むシフトは、全ての幅と向きと量で module の中に留まる。どちらも参照実行器と等しい。
#[test]
fn comparisons_and_shifts_by_a_register_stay_in_the_module() {
    let stays = |code: &[u8], data: u128, xmm: [u128; 2], mxcsr: u32| {
        let stats = matches(code, data, xmm, mxcsr, direct).stats();
        assert!(stats.optimized_steps > 100 && stats.fallbacks.inside == 0, "{code:02x?} {data:#x} {xmm:x?} {mxcsr:#x}: {stats:?}");
    };
    for comparison in comparisons() {
        for (round, form) in FORMS.into_iter().enumerate() {
            let code = compared(comparison, form);
            for (i, a) in PLAIN.into_iter().enumerate() {
                for (j, b) in PLAIN.into_iter().enumerate() {
                    let mxcsr = MXCSRS[i.wrapping_add(j).wrapping_add(round) % MXCSRS.len()];
                    let (x, y) = (lanes(comparison.3, a, 1.0), lanes(comparison.3, b, 1.0));
                    stays(&code, y, [x, y], mxcsr);
                }
            }
        }
    }
    let value = 0x8123_4567_89AB_CDEF_7EDC_BA98_F654_3210u128;
    for opcode in [0xD1u8, 0xD2, 0xD3, 0xE1, 0xE2, 0xF1, 0xF2, 0xF3] {
        for form in FORMS {
            // movaps xmm2, xmm0; シフト xmm2, 二つ目; movd ecx, xmm2
            let modrm = if form == 0xC0 { 0xD2 } else { form | (2 << 3) };
            let code = [0x0F, 0x28, 0xD0, 0x66, 0x0F, opcode, modrm, 0x66, 0x0F, 0x7E, 0xD1];
            for count in [0u64, 1, 15, 16, 17, 31, 32, 33, 63, 64, 65, 255, 1 << 32, (1 << 32) | 1, 1 << 63, u64::MAX] {
                // 上の 64 ビットは量に入らない。
                let count = u128::from(count) | (3 << 64);
                for value in [value, count] {
                    stays(&code, count, [value, count], 0);
                }
            }
        }
    }
}

/// CMPPD のマスクを使う床関数の形 (差分のマスクで 1.0 を選んで引く) は、マスクを正規化数と取り違えずに計算する:
/// マスクの欄は NaN か 0 のビットなので、続く計算は入力の番人で参照実行器へ抜ける。
#[test]
fn a_mask_is_not_taken_for_a_number() {
    for double in [false, true] {
        for packed in [false, true] {
            let prefix = match (double, packed) {
                (false, true) => None,
                (true, true) => Some(0x66),
                (false, false) => Some(0xF3),
                (true, false) => Some(0xF2),
            };
            // add xmm0, xmm1 (和は正規化数と分かる); cmplt xmm0, xmm1; add xmm0, xmm1; movaps xmm0, xmm1
            let mut code = Vec::new();
            for (opcode, imm) in [(0x58, None), (0xC2, Some(1)), (0x58, None)] {
                code.extend(prefix);
                code.extend([0x0F, opcode, 0xC1]);
                code.extend(imm);
            }
            code.extend([0x0F, 0x28, 0xC1]);
            for x in [-3.0, 3.0] {
                matches(&code, 0, [lanes(double, x, 1.0), lanes(double, 2.0, 2.0)], 0x1FA0, direct);
            }
        }
    }
}
