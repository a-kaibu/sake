//! 64 ビットの x86 のブロック: 持ち上げ・簡約・重複ロードの削減が、参照実行器 (sake-x64) と止まり方・状態・メモリまで
//! 一致し、簡約の前後が全ての入口の状態で同値である。

use sake_cpu::exec::BlockLimit;
use sake_harness::{Flat, Rng};
use sake_harness::x64::{CODE, Case, reference, shown};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::Stop;
use sake_ssa::simplify::simplify;
use sake_ssa::x64::eval::{Ran, eval_watched};
use sake_ssa::lift::Reach;
use sake_ssa::x64::lift::{lift, reach};
use sake_ssa::x64::Block;
use sake_x64::exec::{fetch_decode, step};
use sake_x64::inst::Op;

use super::harness::{kind, length};
use super::smt::simplify_is_equivalent;

/// 種 `seed` から、持ち上げる命令が最大 `count` 個の場合を作る ([`sake_harness::x64::case`])。
fn case(seed: u64, count: usize) -> Case {
    sake_harness::x64::case(seed, count, |ram, rip| {
        let block = lift(ram, rip, None, BlockLimit::ONE);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    })
}

/// 先頭から続く `count` 個までの命令 (解読できない所で終わる)。
fn instructions(case: &Case, count: usize) -> Vec<Op> {
    let mut ram = case.ram.clone();
    core::iter::successors(fetch_decode(&mut ram.clone(), CODE).ok().map(|inst| (CODE, inst)), |(rip, inst)| {
        let next = rip.wrapping_add(u64::from(inst.len));
        fetch_decode(&mut ram, next).ok().map(|inst| (next, inst))
    })
    .map(|(_, inst)| inst.op)
    .take(count)
    .collect()
}

/// ブロックを実行して、参照実行器と比べる。参照の結果を返す。
fn compare(seed: u64, name: &str, block: &Block, case: &Case) -> Ran {
    let mut expected_ram = case.ram.clone();
    let sake_harness::x64::Ran { steps, cpu, left, rewritten } = reference(&case.cpu, &mut expected_ram, block.steps.len(), (block.start, block.end));
    let expected = Ran { steps, cpu, left, rewritten };
    let mut got_ram = case.ram.clone();
    let mut got = eval_watched(block, &case.cpu, &mut got_ram, |_| false).unwrap_or_else(|refused| panic!("種 {seed} ({name}): {refused:?}"));
    // 完了しない命令の前で止まったら、その命令は参照実行器で動かす (失敗までに書く命令もある)。
    assert!(!got.left || step(&mut got.cpu, &mut got_ram).is_err(), "種 {seed} ({name}): 完了する命令の前で止まった");
    assert!(
        expected == got && expected_ram == got_ram,
        "種 {seed} ({name}): 入口 {}\n参照 {} {} {} {}\nブロック {} {} {} {}\nメモリの一致 {}\n命令 {:x?}",
        shown(&case.cpu),
        expected.steps,
        expected.left,
        expected.rewritten,
        shown(&expected.cpu),
        got.steps,
        got.left,
        got.rewritten,
        shown(&got.cpu),
        expected_ram == got_ram,
        instructions(case, expected.steps.saturating_add(1)),
    );
    expected
}

/// 種 `seed` の場合を持ち上げたブロックと、その変換が参照実行器と同じに動く。
fn rewrites_match(seed: u64, case: &Case) -> (Block, Block, Ran) {
    let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
    assert!(block.well_formed(), "種 {seed}: 約束が成り立たない");
    let ran = compare(seed, "持ち上げ", &block, case);
    let simple = simplify(&block);
    assert!(simple.well_formed(), "種 {seed}: 簡約で約束が崩れた");
    assert!(simplify(&simple) == simple, "種 {seed}: 二度目の簡約でブロックが変わった");
    compare(seed, "簡約", &simple, case);
    let deduped = simplify(&dedupe_loads(&simple));
    compare(seed, "重複ロードの削減", &deduped, case);
    (block, simple, ran)
}

/// 無作為な命令の列を持ち上げたブロックと、それを簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
fn x64_blocks_and_their_rewrites_match_the_reference() {
    let mut seen = std::collections::BTreeSet::new();
    // 値の数、簡約した後の値の数、完了した命令、途中で止まった・書き換えた・分岐で終わったブロック。
    let mut tally = [0usize; 6];
    for seed in 0..6000u64 {
        let case = case(seed, length(seed, 16));
        let (block, simple, ran) = rewrites_match(seed, &case);
        let counts = [block.nodes.len(), simple.nodes.len(), ran.steps, usize::from(ran.left), usize::from(ran.rewritten), usize::from(block.stop == Stop::Branch)];
        tally.iter_mut().zip(counts).for_each(|(sum, count)| *sum = sum.strict_add(count));
        seen.extend(instructions(&case, ran.steps).iter().map(kind));
    }
    let [lifted, kept, completed, left, rewritten, branches] = tally;
    assert!(completed > 20_000 && left > 200 && rewritten > 20 && branches > 200, "偏っている: {tally:?}");
    assert!(kept.wrapping_mul(5) < lifted.wrapping_mul(3), "値 {lifted} 個が {kept} 個にしか減らない");
    let kinds = [
        "Alu", "Test", "Mov", "MovExtend", "Lea", "Xchg", "Unary", "MulDiv", "Imul", "Shift", "DoubleShift", "Bit", "BitScan", "Bswap", "Xadd", "Cmpxchg", "Setcc", "Cmov", "Push", "Pop", "Leave",
        "Lahf", "Sahf", "Flag", "Extend", "SignSplit", "Xlat", "Nop", "Jmp", "Jcc", "Call", "Ret", "Loop",
    ];
    let missing: Vec<&str> = kinds.into_iter().filter(|kind| !seen.contains(*kind)).collect();
    assert!(missing.is_empty(), "生成が届かない命令: {missing:?}");
}

/// 無作為な命令の列のブロックで、簡約の前後は全ての入口の状態で同値である。
#[test]
fn simplify_is_equivalent_on_x64_blocks() {
    simplify_is_equivalent(0..100, |seed| {
        let case = case(seed.wrapping_add(10_000), length(seed, 12));
        lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX)
    });
}

/// 命令の種類だけで決めた区切りは、持ち上げが実際に終わる所と同じ。
#[test]
fn the_x64_reach_is_where_the_lifter_ends() {
    let mut rng = Rng::new(0x64);
    let (mut inside, mut last, mut before) = (0, 0, 0);
    // 正準な番地の端に置いた分岐は、直接の分岐先が正準でないことがある。
    for start in [CODE, 0x7FFF_FFFF_F000] {
        for _ in 0..200_000 {
            let mut ram = Flat { base: start, read_only: u64::MAX, bytes: (0..32).map(|_| rng.byte()).collect() };
            if rng.chance() {
                ram.bytes[0] = 0x0F;
            }
            let Ok(inst) = fetch_decode(&mut ram, start) else { continue };
            let block = lift(&mut ram, start, None, BlockLimit::ONE);
            let expected = match reach(inst.op) {
                Reach::Inside => (1, Stop::Limit),
                Reach::Last => (1, Stop::Branch),
                Reach::Before(stop) => (0, stop),
            };
            assert_eq!((block.steps.len(), block.stop), expected, "{inst:?}");
            *match reach(inst.op) {
                Reach::Inside => &mut inside,
                Reach::Last => &mut last,
                Reach::Before(_) => &mut before,
            } += 1;
        }
    }
    assert!(inside > 50_000 && last > 10_000 && before > 10_000, "偏っている: {inside} {last} {before}");
}
