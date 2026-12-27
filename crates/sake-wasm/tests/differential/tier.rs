//! 最適化の段の差分試験: 一度走ったブロックを最適化の段へ上げ、同じ場合をもう一度走らせて、
//! 止まり方・命令の数・状態・メモリが参照実行器と等しいことを確かめる。

use proptest::prelude::*;

use sake_cpu::Reg;

use super::harness::{DATA, Jit, case, compare_case, direct, eager, mmx_case, same_for, sse_case, x87_case};

mod loops;
use self::loops::loop_matches;
pub(crate) use self::loops::{ram_matches};
mod structure;
use self::structure::{KEEPS_EBX, accesses, tier_module};
mod mixing;
mod faults;


/// 同じ場合を二度走らせる (二度目は最適化の段のブロックを使う)。
fn twice(seed: u64, count: usize, rewrite: bool, translator: &mut Jit) -> Result<(), String> {
    compare_case(seed, case(seed, count, rewrite), translator)?;
    compare_case(seed, case(seed, count, rewrite), translator)
}

/// 場合ごとに `make` で作った新しい置き場 (同じアドレスに違うコードを置くので) で、`seeds` の無作為な
/// 命令の列を二度ずつ参照実行器と比べ、統括の数を足し合わせる。
fn random_programs(seeds: u64, make: fn() -> Jit) -> sake_meter::jit::Stats {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..seeds {
        let mut translator = make();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        twice(seed, count, false, &mut translator).unwrap();
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
        total.translated = total.translated.wrapping_add(stats.translated);
    }
    total
}

/// 無作為な命令の列で、一度走ったら最適化の段へ上げたブロックが参照実行器と等しい。
#[test]
fn optimized_blocks_run_the_same_as_the_reference() {
    let stats = random_programs(3000, eager);
    assert!(stats.optimized > 1000, "最適化の段へ上げたブロックが {} 個", stats.optimized);
    assert!(stats.optimized_steps > 4000, "最適化の段が実行した命令が {} 個", stats.optimized_steps);
}

/// SSE の命令の列 (特別な値・MXCSR の隠しと丸め・揃っていない番地・頁を跨ぐアクセスを含み、先頭へ戻って何周もする)
/// を最適化の段で走らせても、参照実行器と止まり方・命令の数・状態 (XMM・MXCSR) ・メモリまで等しい。速い経路
/// (Wasm の f64・f32) と参照実行器へ抜ける道の両方を通る。
#[test]
fn sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier() {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..1500u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 10).unwrap());
        compare_case(seed, sse_case(seed, count), &mut translator).unwrap();
        compare_case(seed, sse_case(seed, count), &mut translator).unwrap();
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
    }
    assert!(total.optimized > 500, "最適化の段へ上げたブロックが {} 個", total.optimized);
    assert!(total.optimized_steps > 20_000, "最適化の段が実行した命令が {} 個", total.optimized_steps);
}

/// x87 の命令の列 (特別な値・制御語の精度と丸めと隠し・スタックの誤り・揃っていない番地・頁を跨ぐアクセスを含み、
/// 先頭へ戻って何周もする) を最適化の段で走らせても、参照実行器と止まり方・命令の数・x87 の状態 (レジスタ・TOP・空き・
/// 状態語・C1・FIP・制御語)・メモリまで等しい。速い経路 (Wasm の f64) と参照実行器へ抜ける道の両方を通る。
#[test]
fn x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier() {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..3000u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 12).unwrap());
        compare_case(seed, x87_case(seed, count), &mut translator).unwrap();
        compare_case(seed, x87_case(seed, count), &mut translator).unwrap();
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
    }
    assert!(total.optimized > 1000, "最適化の段へ上げたブロックが {} 個", total.optimized);
    assert!(total.optimized_steps > 20_000, "最適化の段が実行した命令が {} 個", total.optimized_steps);
}

/// x87 と MMX の命令を混ぜた列を最適化の段で走らせても、参照実行器と止まり方・命令の数・x87 の状態 (MM レジスタが重なる
/// レジスタの 80 ビット・TOP・空きの印・状態語)・XMM・メモリまで等しい。x87 の命令と MMX の命令は別の
/// ブロックになり、f64 の局所変数と v128 の局所変数の間を状態の記憶が渡す。
#[test]
fn mmx_and_x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier() {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..2000u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 12).unwrap());
        compare_case(seed, mmx_case(seed, count), &mut translator).unwrap();
        compare_case(seed, mmx_case(seed, count), &mut translator).unwrap();
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
    }
    assert!(total.optimized > 300, "最適化の段へ上げたブロックが {} 個", total.optimized);
    assert!(total.optimized_steps > 5_000, "最適化の段が実行した命令が {} 個", total.optimized_steps);
}

/// 整数への変換の範囲の境の値 (2^31 - 0.5 は偶数への丸めで範囲の外、-2^31 - 0.5 は中、NaN・無限大) で、
/// CVTSD2SI・CVTTSD2SI・CVTSS2SI・CVTTSS2SI を最適化の段で何周も走らせても、参照実行器と等しい (範囲の外は抜けて
/// 0x80000000 と IE、中は Wasm の変換)。
#[test]
fn conversions_to_int_at_the_range_edges_run_the_same() {
    // cvtsd2si eax, xmm0; cvttsd2si ecx, xmm0; cvtss2si edx, xmm1; cvttss2si esi, xmm1; jmp 先頭
    let code = [0xF2, 0x0F, 0x2D, 0xC0, 0xF2, 0x0F, 0x2C, 0xC8, 0xF3, 0x0F, 0x2D, 0xD1, 0xF3, 0x0F, 0x2C, 0xF1, 0xEB, 0xEE];
    let doubles = [2_147_483_647.5f64, 2_147_483_647.49, 2_147_483_648.0, -2_147_483_648.5, -2_147_483_648.51, -2_147_483_649.0, 0.5, 1.5, -2.5, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE / 2.0];
    let singles = [2_147_483_648.0f32, -2_147_483_648.0, 2_147_483_520.0, -2_147_483_904.0, 0.5, 2.5, f32::NAN];
    for (at, double) in doubles.iter().enumerate() {
        let single = singles[at % singles.len()];
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        cpu.set_reg(Reg::Esp, DATA.checked_add(0x1000).unwrap());
        cpu.sse.set_xmm(0, u128::from(double.to_bits()));
        cpu.sse.set_xmm(1, u128::from(single.to_bits()));
        // 精度のフラグが立った既定の MXCSR (速い経路) と、立っていない MXCSR (初めの不正確な変換で抜ける)。
        for mxcsr in [0x1FA0, 0x1F80] {
            cpu.sse.set_mxcsr(mxcsr).unwrap();
            loop_matches(&code, cpu, 40);
        }
    }
}

/// 初めから最適化の段で翻訳する (baseline で数えない) 製品の形でも、無作為な命令の列で参照実行器と
/// 等しい。最初の命令を持ち上げないブロックは、その命令だけの baseline のブロックになる。
#[test]
fn directly_optimized_blocks_run_the_same_as_the_reference() {
    let stats = random_programs(2000, direct);
    assert!(stats.optimized > 1000, "最適化の段で翻訳したブロックが {} 個", stats.optimized);
    assert!(stats.translated > stats.optimized, "baseline のブロック (持ち上げない命令で始まる) が無い");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 初めから最適化の段で翻訳する形で、自分を書き換えるプログラムでも参照実行器と等しい。
    #[test]
    fn directly_optimized_blocks_that_rewrite_their_code_run_the_same(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = direct();
        prop_assert_eq!(twice(seed, count, true, &mut translator), Ok(()));
    }

    /// 自分を書き換えるプログラムでも、最適化の段のブロックは参照実行器と等しい。
    #[test]
    fn optimized_blocks_that_rewrite_their_code_run_the_same(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = eager();
        prop_assert_eq!(twice(seed, count, true, &mut translator), Ok(()));
    }
}


/// 割り算の引数: 境目の値 (0・±1・符号の境・幅の端) と無作為な値。
fn division_operand() -> impl Strategy<Value = u32> {
    prop_oneof![
        prop::sample::select(vec![0u32, 1, 2, 3, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0xFFFF_FFFE, 0xFFFF_FF80, 0xFFFF_8000]),
        0u32..0x100,
        any::<u32>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// `inc ecx; div/idiv (8・16・32 ビット) ebx; inc ecx; hlt` を、境目の被除数と除数 (0 は #DE、商が
    /// 収まらなければ #DE) で、最適化の段のブロックが参照実行器と等しく走る (割り算は最適化の段で持ち上げ、
    /// #DE は命令の前の状態で抜ける)。
    #[test]
    fn divisions_in_optimized_blocks_match_the_reference(form in 0usize..6, eax in division_operand(), edx in division_operand(), ebx in division_operand()) {
        const FORMS: [&[u8]; 6] = [&[0xF7, 0xF3], &[0xF7, 0xFB], &[0x66, 0xF7, 0xF3], &[0x66, 0xF7, 0xFB], &[0xF6, 0xF3], &[0xF6, 0xFB]];
        let division = FORMS[form];
        let code: Vec<u8> = [&[0x41u8][..], division, &[0x41, 0xF4]].concat();
        let mut start = sake_cpu::Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Eax, eax);
        start.set_reg(Reg::Edx, edx);
        start.set_reg(Reg::Ebx, ebx);
        let translator = loop_matches(&code, start, 100);
        prop_assert!(translator.stats().optimized_steps > 0, "{:?}", translator.stats());
        prop_assert_eq!(translator.block(super::harness::CODE).map(|block| block.insts), Some(3));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// 定数で割る、被除数が 32 ビットに収まる割り算 (`xor edx, edx; mov ebx, K; div ebx`、`cdq; mov ebx, K; idiv ebx`、
    /// 16・8 ビットの形) は簡約で掛け算とシフトになり、最適化の段のブロックが参照実行器と等しく走る (除数 0 と
    /// 符号つきの -1 は割り算のまま #DE を確かめる)。
    #[test]
    fn constant_divisions_in_optimized_blocks_match_the_reference(form in 0usize..6, eax in division_operand(), edx in division_operand(), k in division_operand()) {
        let [k0, k1, k2, k3] = k.to_le_bytes();
        let forms: [Vec<u8>; 6] = [
            vec![0x31, 0xD2, 0xBB, k0, k1, k2, k3, 0xF7, 0xF3],
            vec![0x99, 0xBB, k0, k1, k2, k3, 0xF7, 0xFB],
            vec![0x31, 0xD2, 0x66, 0xBB, k0, k1, 0x66, 0xF7, 0xF3],
            vec![0x66, 0x99, 0x66, 0xBB, k0, k1, 0x66, 0xF7, 0xFB],
            vec![0x30, 0xE4, 0xB3, k0, 0xF6, 0xF3],
            vec![0x66, 0x98, 0xB3, k0, 0xF6, 0xFB],
        ];
        let code: Vec<u8> = [&[0x41u8][..], &forms[form], &[0x41, 0xF4]].concat();
        let mut start = sake_cpu::Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Eax, eax);
        start.set_reg(Reg::Edx, edx);
        let translator = loop_matches(&code, start, 100);
        prop_assert!(translator.stats().optimized_steps > 0, "{:?}", translator.stats());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// `inc ecx; mul/imul (8・16・32 ビット) ebx; inc ecx; hlt` を、境目と無作為な値で、最適化の段のブロックが
    /// 参照実行器と等しく走る (オペランド一つの掛け算は最適化の段で持ち上げ、積の上位と CF・OF を作る)。
    #[test]
    fn multiplications_in_optimized_blocks_match_the_reference(form in 0usize..6, eax in division_operand(), edx in division_operand(), ebx in division_operand()) {
        const FORMS: [&[u8]; 6] = [&[0xF7, 0xE3], &[0xF7, 0xEB], &[0x66, 0xF7, 0xE3], &[0x66, 0xF7, 0xEB], &[0xF6, 0xE3], &[0xF6, 0xEB]];
        let code: Vec<u8> = [&[0x41u8][..], FORMS[form], &[0x41, 0xF4]].concat();
        let mut start = sake_cpu::Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Eax, eax);
        start.set_reg(Reg::Edx, edx);
        start.set_reg(Reg::Ebx, ebx);
        let translator = loop_matches(&code, start, 100);
        prop_assert!(translator.stats().optimized_steps > 0, "{:?}", translator.stats());
        prop_assert_eq!(translator.block(super::harness::CODE).map(|block| block.insts), Some(3));
    }
}

/// In both scalar widths, the small origin fact keeps sign, signed zero, rounding, exits and MXCSR behavior.
#[test]
fn integer_derived_products_and_unknown_inputs_match_the_reference() {
    use sake_cpu::Cpu;

    let double = [0xF2, 0x0F, 0x2A, 0xC0, 0xF2, 0x0F, 0x2A, 0xCA, 0xF2, 0x0F, 0x59, 0xC1, 0xEB, 0, 0xF4];
    let single = [0xF3, 0x0F, 0x2A, 0xC0, 0xF3, 0x0F, 0x2A, 0xCA, 0x0F, 0x28, 0xD1, 0xF3, 0x0F, 0x59, 0xC2, 0xEB, 0, 0xF4];
    for (code, product_step) in [(&double[..], 3u64), (&single[..], 4)] {
        let mut ram = super::harness::Ram::new(false);
        ram.bytes[..code.len()].copy_from_slice(code);
        let mut tier = direct();
        for a in [i32::MIN, -16_777_217, -1, 0, 1, 16_777_217, i32::MAX] {
            for b in [i32::MIN, -1, 0, 1, i32::MAX] {
                let mut cpu = Cpu::new(super::harness::CODE);
                cpu.set_reg(Reg::Eax, a.cast_unsigned());
                cpu.set_reg(Reg::Edx, b.cast_unsigned());
                // High lane preservation matters for MULSS (MOVAPS copies another register).
                cpu.sse.set_xmm(0, 0xfe01_0203_0405_0607_0809_0a0b_0c0d_0e0f);
                for mxcsr in [0x1FA0, 0x1F80, 0x3FA0, 0x9FA0, 0x1FE0, 0x0FA0] {
                    cpu.sse.set_mxcsr(mxcsr).unwrap();
                    let (_, got) = same_for(&mut tier, &ram, cpu, None, product_step);
                    if mxcsr == 0x1FA0 && a == 0 && b == -1 {
                        let got = got.sse.reg(0);
                        if product_step == 3 {
                            assert_eq!(got & u128::from(u64::MAX), u128::from((-0.0f64).to_bits()));
                        } else {
                            assert_eq!(got & u128::from(u32::MAX), u128::from((-0.0f32).to_bits()));
                        }
                    }
                    // Verify the statepoint just before the multiply and the exit just after it.
                    same_for(&mut tier, &ram, cpu, None, product_step - 1);
                    same_for(&mut tier, &ram, cpu, None, product_step + 2);
                }
            }
        }
        assert!(tier.stats().optimized_steps > 500);
    }
    // cvtsi2ss xmm0,eax; cvtsi2ss xmm1,edx; movss xmm1,xmm2; mulss xmm0,xmm1
    let overwritten = [0xF3, 0x0F, 0x2A, 0xC0, 0xF3, 0x0F, 0x2A, 0xCA, 0xF3, 0x0F, 0x10, 0xCA, 0xF3, 0x0F, 0x59, 0xC1, 0xEB, 0, 0xF4];
    for bits in [0i32, 1, 0x0080_0000, i32::MIN, 0x7F80_0000, 0x7F7F_FFFF, 0x7F80_0001, 0x7FC0_0000] {
        let mut cpu = Cpu::new(super::harness::CODE);
        cpu.sse.set_mxcsr(0x1FA0).unwrap();
        cpu.set_reg(Reg::Eax, i32::MIN.cast_unsigned());
        cpu.set_reg(Reg::Edx, 1);
        cpu.sse.set_xmm(2, u128::from(bits.cast_unsigned()));
        for budget in [3, 4, 8] {
            loop_matches(&overwritten, cpu, budget);
        }
    }
}

/// LOCK CMPXCHG8B の輪 (一周ごとに ECX:EBX を変えるので、等しい周と違う周が交互に来る) は、参照実行器と等しく、
/// module の中で計算する。
#[test]
fn a_cmpxchg8b_loop_stays_in_the_module() {
    // lock cmpxchg8b [esp-16]; sete cl; inc ebx
    let body = [0xF0, 0x0F, 0xC7, 0x4C, 0x24, 0xF0, 0x0F, 0x94, 0xC1, 0x43];
    let start = 0x0102_0304_0506_0708u64.to_le_bytes();
    let (ram, cpu) = super::x87::entry(&body, &[(16, &start)], &[], 0x027F, 0);
    let stats = ram_matches(&ram, cpu, 300).stats();
    assert!(stats.optimized_steps > 500 && stats.fallbacks.inside < 6, "{stats:?}");
}
