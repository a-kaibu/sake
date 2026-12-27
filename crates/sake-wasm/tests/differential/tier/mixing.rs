//! 段を混ぜた実行の試験。

use sake_cpu::exec::BlockLimit;
use sake_cpu::Reg;
use crate::harness::{ALIAS, DATA, Jit, eager, program, same_for};

/// `bt eax, ecx; add eax, 1; dec ecx; jnz 先頭; hlt`: 最初の命令を持ち上げない (BT) ブロックは、その
/// 命令だけのブロックに作り直され、続きの `add` からのブロックが最適化の段へ上がる。どの回でも参照実行器と
/// 等しい。
#[test]
pub(super) fn a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up() {
    use sake_cpu::{Cpu, Reg};
    const CODE: [u8; 10] = [0x0F, 0xA3, 0xC8, 0x83, 0xC0, 0x01, 0x49, 0x75, 0xF7, 0xF4];
    let mut ram = crate::harness::Ram::new(false);
    ram.bytes[..CODE.len()].copy_from_slice(&CODE);
    let mut start = Cpu::new(crate::harness::CODE);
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
    for mut translator in [eager(), crate::harness::direct()] {
        thrice(&mut translator);
        let rest = crate::harness::CODE.wrapping_add(3);
        assert_eq!(translator.block(crate::harness::CODE).map(|block| block.insts), Some(1));
        assert!(translator.block(rest).is_some_and(|block| block.insts == 3), "{:?}", translator.block(rest));
        assert!(translator.stats().optimized_steps > 50, "{:?}", translator.stats());
        // 作り直したブロックは古いものを捨てて置き換え、置き場のバイト数は置いているブロックの和。
        let placed: Vec<&sake_wasm::translate::Block> = (0..CODE.len()).filter_map(|at| translator.block(crate::harness::CODE.wrapping_add(u32::try_from(at).unwrap()))).collect();
        assert_eq!((translator.blocks(), translator.bytes()), (placed.len(), placed.iter().map(|block| block.wasm.len()).sum()));
    }
    // 作り直すブロックは置く前に捨てる: 置き場が二つでも、作り直したブロックが古いブロックの分の場所を
    // とって追い出し合わず、最適化したブロックが走り続ける (3 回の 444 命令のうち 400 より多く)。
    let tight = sake_wasm::dispatch::Limits { blocks: 2, ..sake_wasm::dispatch::Limits::DEFAULT };
    let mut translator: Jit = sake_wasm::dispatch::Translator::new(crate::harness::Wasmi::new().unwrap(), sake_wasm::TargetProfile { block_limit: BlockLimit::MAX, tiering: sake_wasm::Tiering::After(1), translate_after: 0, batch_after: 0, regions: sake_wasm::region::Regions::Joined }, tight);
    thrice(&mut translator);
    assert!(translator.stats().optimized_steps > 400, "作り直しで最適化したブロックを追い出した: {:?}", translator.stats());
}

/// 別名の頁への書き込みを挟んだ同じ番地の二つの読み出し (`mov eax, [DATA+0x10]`、
/// `mov [ALIAS+0x10], ecx`、`mov edx, [DATA+0x10]` の繰り返し)。ALIAS の頁は DATA の頁と同じ実体で、
/// 二つ目の読み出しは書いた値を返す。最適化の段のブロックも参照実行器と等しい (重複ロードの削減が
/// 書き込みを越えない)。
#[test]
pub(super) fn a_load_after_a_store_through_an_alias_sees_the_store_in_optimized_blocks() {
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
pub(super) fn a_loop_mixing_tiers_counts_each_block_in_its_own_tier() {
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
