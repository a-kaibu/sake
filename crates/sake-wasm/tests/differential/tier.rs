//! 最適化の段の差分試験: 一度走ったブロックを最適化の段へ上げ、同じ場合をもう一度走らせて、
//! 止まり方・命令の数・状態・メモリが参照実行器と等しいことを確かめる。

use sake_cpu::exec::BlockLimit;
use proptest::prelude::*;

use sake_cpu::Reg;

use super::harness::{ALIAS, DATA, Jit, case, compare_case, direct, eager, program, mmx_case, same_for, sse_case, x87_case};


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


/// `code` を CODE に置き、`start` から実行量 `budget` で、一度目 (最適化の段へ上がる) と二度目 (その段で
/// 走る) のどちらも参照実行器と等しいことを確かめる。統括を返す。
fn loop_matches(code: &[u8], start: sake_cpu::Cpu, budget: u64) -> Jit {
    let mut ram = super::harness::Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    ram_matches(&ram, start, budget)
}

/// 用意済みの `ram` で `start` から実行量 `budget` を、一度目 (最適化の段へ上がる) と二度目 (その段で走る)
/// のどちらも参照実行器と等しいことを確かめる。統括を返す。
pub(super) fn ram_matches(ram: &super::harness::Ram, start: sake_cpu::Cpu, budget: u64) -> Jit {
    let mut translator = eager();
    let (mut cpu, mut memory) = (start, ram.clone());
    let expected = sake_cpu::exec::run(&mut cpu, &mut memory, None, budget);
    for _ in 0..2 {
        let (mut got_cpu, mut got_memory) = (start, ram.clone());
        let got = translator.run(&mut got_cpu, &mut got_memory, None, budget).unwrap();
        assert_eq!((got, got_cpu), (expected, cpu), "実行量 {budget}");
        assert_eq!(got_memory, memory);
    }
    translator
}

/// 倍精度で作った XMM の半分 (正規化数) の下位 32 ビットを単精度で読む計算 (`addsd xmm0, xmm2; addss xmm1, xmm0;
/// jmp 先頭`) は、下位 32 ビットが単精度の非正規化数なら入力の番人で参照実行器へ抜け、DE を立てる (倍精度で分かった
/// 値の番人を単精度では省かない)。正規化数 (0x3F800000) の場合は抜けずに何周も回る。
#[test]
fn a_half_made_as_a_double_is_checked_when_read_as_a_single() {
    // addsd xmm0, xmm2; addss xmm1, xmm0; jmp 先頭
    let code = [0xF2, 0x0F, 0x58, 0xC2, 0xF3, 0x0F, 0x58, 0xC8, 0xEB, 0xF6];
    for (low, budget) in [(1u64, 30u64), (0x0080_0000, 30), (0x3F80_0000, 31)] {
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        cpu.sse.set_xmm(0, u128::from(0x3FF0_0000_0000_0000u64 | low));
        cpu.sse.set_xmm(1, u128::from(1.5f32.to_bits()));
        cpu.sse.set_xmm(2, u128::from(0.0f64.to_bits()));
        cpu.sse.set_mxcsr(0x1FA0).unwrap();
        loop_matches(&code, cpu, budget);
    }
}

/// XMM の欄を写した値の広い書き込み (`movaps xmm1, xmm0; movss xmm0, xmm2; movups [esi], xmm1; dec ecx; jnz 先頭`)
/// は、書き込みの値が xmm0 の読み出しでも、間に xmm0 を書いたので xmm0 の半分を直に書かない (写した時の値を書く)。
/// どの実行量でも参照実行器と等しい。
#[test]
fn a_wide_store_of_a_copied_xmm_writes_the_value_before_a_later_write() {
    use sake_cpu::{Cpu, Reg};
    let code = [0x0F, 0x28, 0xC8, 0xF3, 0x0F, 0x10, 0xC2, 0x0F, 0x11, 0x0E, 0x49, 0x75, 0xF3];
    for budget in [1u64, 4, 7, 10, 13, 16, 30] {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, 6);
        start.set_reg(Reg::Esi, super::harness::DATA);
        start.sse.set_xmm(0, 0x0123_4567_89AB_CDEF_1122_3344_5566_7788);
        start.sse.set_xmm(2, 0x99AA_BBCC_DDEE_FF00_0F1E_2D3C_4B5A_6978);
        loop_matches(&code, start, budget);
    }
}

/// 自分へ戻る短い繰り返し (`add eax, ecx; dec ecx; jnz 先頭`) は、最適化の段の一度の呼び出しの中で
/// 何周も回り、どの実行量・回数でも参照実行器と等しい。
#[test]
fn a_loop_to_its_own_start_runs_many_rounds_in_one_call() {
    use sake_cpu::{Cpu, Reg};
    for (rounds, budget) in [(1u32, 100u64), (2, 100), (1000, 5000), (1000, 2999), (1000, 3000), (1000, 3001), (5000, 7)] {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, rounds);
        let translator = loop_matches(&[0x01, 0xC8, 0x49, 0x75, 0xFB, 0xF4], start, budget);
        let stats = translator.stats();
        if rounds == 1000 && budget >= 3000 {
            assert!(stats.calls < 50, "{rounds} 周で {} 回呼んだ", stats.calls);
        }
    }
}

/// 抜ける statepoint で入口の値のままのレジスタも、繰り返しが変えるなら書き戻す。`nop; inc eax;
/// dec ecx; jnz 先頭` で、二周目より後に `nop` の後で尽きる (EAX は周の入口の値のままだが、記憶の
/// 値より進んでいる)。どの実行量でも参照実行器と等しい。
#[test]
fn an_exit_writes_back_what_the_loop_changed() {
    use sake_cpu::{Cpu, Reg};
    for budget in 1u64..40 {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, 6);
        start.set_reg(Reg::Ebx, 0x1234_5678);
        loop_matches(&KEEPS_EBX, start, budget);
    }
}

/// 周の終わりで入れ替わるレジスタ (`xchg eax, ecx; xchg ecx, edx; dec ebx; jnz 先頭`) は、次の周の入口へ
/// 一度に写す (最適化の段は入口のレジスタを入口の局所変数のまま読むので、一つずつ写すと先に写した値を
/// 読む)。どの実行量でも参照実行器と等しい。
#[test]
fn a_loop_that_swaps_registers_starts_each_round_with_the_swapped_values() {
    use sake_cpu::{Cpu, Reg};
    for budget in [1u64, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 100] {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Eax, 1);
        start.set_reg(Reg::Ecx, 2);
        start.set_reg(Reg::Edx, 3);
        start.set_reg(Reg::Ebx, 20);
        let translator = loop_matches(&[0x91, 0x87, 0xD1, 0x4B, 0x75, 0xFA, 0xF4], start, budget);
        if budget == 100 {
            assert!(translator.stats().calls < 10, "{:?}", translator.stats());
        }
    }
}

/// `nop; inc eax; dec ecx; jnz 先頭; hlt`。
const KEEPS_EBX: [u8; 6] = [0x90, 0x40, 0x49, 0x75, 0xFB, 0xF4];

/// 最適化の段の module が状態の記憶の欄 `offset` を (読む, 書く) 回数 (i32.load・i32.store の数)。
fn accesses(wasm: &[u8], offset: u32) -> (usize, usize) {
    let (mut loads, mut stores) = (0usize, 0usize);
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        let mut reader = body.get_operators_reader().unwrap();
        while !reader.eof() {
            let operator = reader.read().unwrap();
            let (count, memarg) = if let wasmparser::Operator::I32Load { memarg } = operator {
                (&mut loads, memarg)
            } else if let wasmparser::Operator::I32Store { memarg } = operator {
                (&mut stores, memarg)
            } else {
                continue;
            };
            if memarg.offset == u64::from(offset) && matches!(memarg.target, wasmparser::MemArgTarget::Memory(0)) {
                *count = count.wrapping_add(1);
            }
        }
    }
    (loads, stores)
}

/// 命令の列 `code` を CODE に置いて持ち上げ、簡約し、最適化の段の module にする。
fn tier_module(code: &[u8]) -> Vec<u8> {
    let mut ram = super::harness::Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    let block = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, super::harness::CODE, None, BlockLimit::MAX));
    sake_wasm::tier::module(&sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory), &block).unwrap()
}

/// 繰り返しが入口の値のまま残すレジスタ (`nop; inc eax; dec ecx; jnz 先頭` の EBX) は、どの抜け道でも
/// 記憶へ書き戻さない。変えるレジスタ (EAX・ECX) と、EFLAGS の `dec` の作り方 (LAZY_OP・LAZY_A・LAZY_B) は
/// 抜け道 (周の入口へ戻る・終わり) ごとに書く。TF で一度も走らなければ書かない。周を繰り返すときは
/// 記憶へ書かない (局所変数に持つ)。
#[test]
fn registers_the_loop_keeps_are_not_written_back() {
    let wasm = tier_module(&KEEPS_EBX);
    let slot = |reg: sake_cpu::Reg| sake_wasm::abi::REGS.wrapping_add(reg.number().wrapping_mul(4));
    for kept in [sake_cpu::Reg::Ebx, sake_cpu::Reg::Edx, sake_cpu::Reg::Esp, sake_cpu::Reg::Ebp, sake_cpu::Reg::Esi, sake_cpu::Reg::Edi] {
        assert_eq!(accesses(&wasm, slot(kept)).1, 0, "{kept:?}");
    }
    for changed in [slot(sake_cpu::Reg::Eax), slot(sake_cpu::Reg::Ecx)] {
        assert_eq!(accesses(&wasm, changed).1, 2, "{changed}");
    }
    for lazy in [sake_wasm::abi::LAZY_OP, sake_wasm::abi::LAZY_A, sake_wasm::abi::LAZY_B] {
        assert_eq!(accesses(&wasm, lazy).1, 2, "{lazy}");
    }
}

/// `bt eax, ecx; add eax, 1; dec ecx; jnz 先頭; hlt`: 最初の命令を持ち上げない (BT) ブロックは、その
/// 命令だけのブロックに作り直され、続きの `add` からのブロックが最適化の段へ上がる。どの回でも参照実行器と
/// 等しい。
#[test]
fn a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up() {
    use sake_cpu::{Cpu, Reg};
    const CODE: [u8; 10] = [0x0F, 0xA3, 0xC8, 0x83, 0xC0, 0x01, 0x49, 0x75, 0xF7, 0xF4];
    let mut ram = super::harness::Ram::new(false);
    ram.bytes[..CODE.len()].copy_from_slice(&CODE);
    let mut start = Cpu::new(super::harness::CODE);
    start.set_reg(Reg::Ecx, 50);
    start.set_reg(Reg::Eax, 3);
    let (mut cpu, mut memory) = (start, ram.clone());
    let expected = sake_cpu::exec::run(&mut cpu, &mut memory, None, 1000);
    // 三回走らせ、どの回も参照実行器と等しい。
    let thrice = |translator: &mut Jit| {
        for _ in 0..3 {
            let (mut got_cpu, mut got_memory) = (start, ram.clone());
            let got = translator.run(&mut got_cpu, &mut got_memory, None, 1000).unwrap();
            assert_eq!((got, got_cpu), (expected, cpu));
            assert_eq!(got_memory, memory);
        }
    };
    // 数えて上がる形と、初めから最適化の段で訳す形 (最初の命令だけの baseline のブロックを直に作る)。
    for mut translator in [eager(), super::harness::direct()] {
        thrice(&mut translator);
        let rest = super::harness::CODE.wrapping_add(3);
        assert_eq!(translator.block(super::harness::CODE).map(|block| block.insts), Some(1));
        assert!(translator.block(rest).is_some_and(|block| block.insts == 3), "{:?}", translator.block(rest));
        assert!(translator.stats().optimized_steps > 50, "{:?}", translator.stats());
        // 作り直したブロックは古いものを捨てて置き換え、置き場のバイト数は置いているブロックの和。
        let placed: Vec<&sake_wasm::translate::Block> = (0..CODE.len()).filter_map(|at| translator.block(super::harness::CODE.wrapping_add(u32::try_from(at).unwrap()))).collect();
        assert_eq!((translator.blocks(), translator.bytes()), (placed.len(), placed.iter().map(|block| block.wasm.len()).sum()));
    }
    // 作り直すブロックは置く前に捨てる: 置き場が二つでも、作り直したブロックが古いブロックの分の場所を
    // とって追い出し合わず、最適化したブロックが走り続ける (3 回の 444 命令のうち 400 より多く)。
    let tight = sake_wasm::dispatch::Limits { blocks: 2, ..sake_wasm::dispatch::Limits::DEFAULT };
    let mut translator: Jit = sake_wasm::dispatch::Translator::new(super::harness::Wasmi::new().unwrap(), sake_wasm::TargetProfile { block_limit: BlockLimit::MAX, tiering: sake_wasm::Tiering::After(1), translate_after: 0, batch_after: 0, regions: sake_wasm::region::Regions::Joined }, tight);
    thrice(&mut translator);
    assert!(translator.stats().optimized_steps > 400, "作り直しで最適化したブロックを追い出した: {:?}", translator.stats());
}

/// 別名の頁への書き込みを挟んだ同じ番地の二つの読み出し (`mov eax, [DATA+0x10]`、
/// `mov [ALIAS+0x10], ecx`、`mov edx, [DATA+0x10]` の繰り返し)。ALIAS の頁は DATA の頁と同じ実体で、
/// 二つ目の読み出しは書いた値を返す。最適化の段のブロックも参照実行器と等しい (重複ロードの削減が
/// 書き込みを越えない)。
#[test]
fn a_load_after_a_store_through_an_alias_sees_the_store_in_optimized_blocks() {
    // inc ecx、dec ebx、jnz 先頭、hlt。
    let code = [sake_harness::aliased_loads(DATA.wrapping_add(0x10), ALIAS.wrapping_add(0x10)).as_slice(), &[0x41, 0x4B, 0x75, 0xEB, 0xF4]].concat();
    let (mut ram, mut cpu) = program(&code);
    ram.alias = Some(sake_harness::Alias { page: ALIAS, of: DATA });
    cpu.set_reg(Reg::Ebx, 20);
    cpu.set_reg(Reg::Ecx, 100);
    let mut translator = eager();
    let (_, after) = same_for(&mut translator, &ram, cpu, None, 1000);
    assert_eq!((after.reg(Reg::Eax), after.reg(Reg::Edx)), (118, 119));
    assert!(translator.stats().optimized_steps > 50, "最適化の段が実行した命令が {} 個", translator.stats().optimized_steps);
}

/// `bt eax, ecx; inc eax; dec ecx; jnz 先頭; hlt` を 10 回: BT だけの基本の段のブロックと、続く
/// `inc`・`dec`・`jnz` の最適化の段のブロックが、一回の呼び出しの中でつながって交互に走る。最適化の段の
/// 命令の数は、実行したブロックの段で数えて 1 周 3 個、10 周で 30 個 (呼び出しを始めたブロックの段で
/// まとめて数えない。レビュー c874c9f §1.5)。
#[test]
fn a_loop_mixing_tiers_counts_each_block_in_its_own_tier() {
    let (ram, mut cpu) = program(&[0x0F, 0xA3, 0xC8, 0x40, 0x49, 0x75, 0xF9, 0xF4]);
    cpu.set_reg(Reg::Ecx, 10);
    cpu.set_reg(Reg::Eax, 3);
    let mut translator = eager();
    // 一度目で段が上がる。二度目は全てのブロックが置かれた後の一回の実行。
    for round in 0..2 {
        let before = translator.stats();
        let (got, _) = same_for(&mut translator, &ram, cpu, None, 1000);
        let after = translator.stats();
        let optimized = after.optimized_steps - before.optimized_steps;
        let compiled = after.compiled - before.compiled;
        let interpreted = after.interpreted - before.interpreted;
        assert_eq!(compiled + interpreted, got.steps, "{round}: {after:?}");
        assert!(optimized <= compiled, "{round}: {after:?}");
        if round == 1 {
            assert_eq!((compiled, interpreted, optimized), (40, 0, 30), "{after:?}");
        }
    }
}

/// 周を繰り返した後、EFLAGS を変えない命令 (`nop`) の後の読み出しが外れる (`nop; mov ebx, [edi];
/// add edi, 0x100; dec ecx; jnz 先頭`)。抜ける statepoint の EFLAGS は周の入口のまま (書き方 Unchanged)
/// だが、周の入口の EFLAGS は前の周の `dec` が作ったもので、記憶の値 (ブロックの入口) より進んでいる。
/// どの実行量でも参照実行器と等しい。
#[test]
fn a_fault_after_an_unchanged_statepoint_writes_the_flags_the_loop_made() {
    use sake_cpu::{Cpu, Flags, Reg};
    const CODE: [u8; 13] = [0x90, 0x8B, 0x1F, 0x81, 0xC7, 0x00, 0x01, 0x00, 0x00, 0x49, 0x75, 0xF4, 0xF4];
    for budget in [1u64, 5, 6, 9, 10, 11, 30, 100] {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, 100);
        start.set_reg(Reg::Edi, 0x6C00);
        start.flags = Flags::from_bits(Flags::CF | Flags::ZF | Flags::OF | Flags::SF);
        let translator = loop_matches(&CODE, start, budget);
        if budget == 100 {
            assert!(translator.stats().optimized_steps > 10, "{:?}", translator.stats());
        }
    }
}

/// 周の中で DF を変え (`std`)、次の周で全ての状態フラグを決める演算 (`add`) の後の読み出しが外れる
/// (`add edi, 0x100; mov ebx, [edi]; std; dec ecx; jnz 先頭`)。`add` の前の EFLAGS は状態フラグの外で周の
/// 入口と等しいが、周の入口の DF は前の周の `std` が立てたもので、記憶の値 (ブロックの入口) と違う。
/// どの実行量でも参照実行器と等しい。
#[test]
fn a_fault_after_a_lazy_statepoint_writes_the_flags_the_loop_made() {
    use sake_cpu::{Cpu, Reg};
    const CODE: [u8; 13] = [0x81, 0xC7, 0x00, 0x01, 0x00, 0x00, 0x8B, 0x1F, 0xFD, 0x49, 0x75, 0xF4, 0xF4];
    for budget in [1u64, 5, 6, 9, 10, 11, 30, 100] {
        let mut start = Cpu::new(super::harness::CODE);
        start.set_reg(Reg::Ecx, 100);
        start.set_reg(Reg::Edi, 0x6B00);
        let translator = loop_matches(&CODE, start, budget);
        if budget == 100 {
            assert!(translator.stats().optimized_steps > 10, "{:?}", translator.stats());
        }
    }
}

/// 整数の読み書き一回ずつを含む命令で、読み出しの失敗、書き込みの失敗、
/// 成功、コードへの書き込みのいずれも、共有された抜け道が参照実行器と同じ状態を返す。
#[test]
fn shared_memory_fault_exit_preserves_the_state_before_the_instruction() {
    use sake_cpu::{Cpu, Flags, Reg};
    use sake_cpu::exec::{Exit, run};
    use super::harness::{CODE, Ram};
    // inc eax; add [edi], eax; jmp $
    let code = [0x40u8, 0x01, 0x07, 0xEB, 0xFE];
    for (address, writable, faults) in [
        (0u32, false, true), (CODE + 0x800, false, true),
        (DATA, false, false), (CODE + 0x800, true, false),
    ] {
        let mut ram = Ram::new(writable);
        ram.bytes[..code.len()].copy_from_slice(&code);
        let mut cpu = Cpu::new(CODE);
        cpu.set_reg(Reg::Eax, 7);
        cpu.set_reg(Reg::Edi, address);
        cpu.flags = Flags::from_bits(Flags::CF | Flags::OF | Flags::ZF);
        let (mut reference_cpu, mut reference_ram) = (cpu, ram.clone());
        let reference = run(&mut reference_cpu, &mut reference_ram, None, 8);
        assert_eq!(matches!(reference.exit, Exit::Fault(_)), faults);
        assert_eq!(reference.steps, if faults { 1 } else { 8 });
        let translator = ram_matches(&ram, cpu, 8);
        assert!(translator.stats().optimized_steps > 0, "{:?}", translator.stats());
    }
}

/// An effectful acyclic block computes a terminal expression after the load;
/// a load fault must still return the preceding statepoint, and a short
/// budget must not perform the load or commit a later register value.
#[test]
fn terminal_inline_survives_memory_fault_and_budget() {
    use super::harness::{CODE, Ram};
    // lea esi,[ecx+8]; mov edx,[ebx]; lea eax,[ecx+4]; jmp +0
    let code = [0x8D, 0x71, 8, 0x8B, 0x13, 0x8D, 0x41, 4, 0xEB, 0];
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    for address in [0, DATA] {
        let mut cpu = sake_cpu::Cpu::new(CODE);
        cpu.set_reg(Reg::Eax, 99);
        cpu.set_reg(Reg::Ecx, u32::MAX - 3);
        cpu.set_reg(Reg::Ebx, address);
        for budget in 1..=4 {
            ram_matches(&ram, cpu, budget);
        }
    }
}

/// 周を繰り返さないブロック (`cmp eax, ecx; jb`、`mov eax, ebx; jmp`) は、値を使うレジスタだけを入口で
/// 読み、他のレジスタは読まず、変えないレジスタは書かない。周を繰り返すブロック (`nop; inc eax; dec ecx; jnz 先頭`) は、変える
/// レジスタ (EAX・ECX) を読み、入口の値のまま残るレジスタは読まない。
#[test]
fn only_the_registers_a_block_uses_are_read_at_entry() {
    use sake_cpu::Reg;
    let slot = |reg: Reg| sake_wasm::abi::REGS.wrapping_add(reg.number().wrapping_mul(4));
    // `mov eax, ebx; jmp`: EAX は書くが読まない (周を繰り返さないので、入口で抜けるとき記憶の EAX は入口の値)。
    for (code, used) in [(&[0x39u8, 0xC8, 0x72, 0x10][..], &[Reg::Eax, Reg::Ecx][..]), (&KEEPS_EBX[..], &[Reg::Eax, Reg::Ecx][..]), (&[0x89, 0xD8, 0xEB, 0x10][..], &[Reg::Ebx][..])] {
        let wasm = tier_module(code);
        for reg in Reg::ALL {
            let expected = usize::from(used.contains(&reg));
            assert_eq!(accesses(&wasm, slot(reg)).0, expected, "{code:x?} {reg:?}");
            if !used.contains(&reg) && reg != Reg::Eax {
                assert_eq!(accesses(&wasm, slot(reg)).1, 0, "{code:x?} {reg:?}");
            }
        }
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

/// 読み書きが三つのブロック (`mov eax, [esi+8]; add eax, [esi+12]; mov [edi+4], eax; jmp`) は、速い経路の
/// 表の先頭と領域の先頭を入口で一度だけ読む (アクセスごとに状態の記憶から読み直さない)。
#[test]
fn the_fast_path_bases_are_read_once_per_block() {
    let wasm = tier_module(&[0x8B, 0x46, 0x08, 0x03, 0x46, 0x0C, 0x89, 0x47, 0x04, 0xEB, 0x10]);
    for offset in [sake_wasm::abi::TLB_BASE, sake_wasm::abi::REGION_BASE] {
        assert_eq!(accesses(&wasm, offset).0, 1, "{offset}");
    }
}

/// 読み書きの速い経路は、頁に載っているかと頁を跨がないかを一度の比較で確かめる (アクセスごとの分岐は一つ)。
#[test]
fn an_access_compares_its_page_once() {
    let count = |code: &[u8]| {
        let wasm = tier_module(code);
        let mut branches = 0u32;
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
            for op in entry.get_operators_reader().unwrap() {
                branches += u32::from(matches!(op.unwrap(), wasmparser::Operator::BrIf { .. }));
            }
        }
        branches
    };
    // jmp だけ; mov eax, [esi+8]; mov ax, [esi+8]; mov al, [esi+8]; mov [edi+4], eax; movsd [edi], xmm0
    let none = count(&[0xEB, 0x10]);
    for access in [&[0x8Bu8, 0x46, 0x08][..], &[0x66, 0x8B, 0x46, 0x08], &[0x8A, 0x46, 0x08], &[0x89, 0x47, 0x04], &[0xF2, 0x0F, 0x11, 0x07]] {
        assert_eq!(count(&[access, &[0xEB, 0x10]].concat()), none + 1, "{access:x?}");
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
