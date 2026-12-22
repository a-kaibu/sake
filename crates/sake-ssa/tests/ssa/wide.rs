//! 64 ビットの CPU のブロックの試験の共通の部分: 持ち上げたブロックとその変換を実行し、参照実行器と止まり方・状態・メモリまで比べる。

use sake_cpu::exec::BlockLimit;
use sake_harness::Flat;
use sake_harness::wide::{CODE, Case, Guest as Reference, reference};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::eval::wide::{Guest, Ran, eval_watched};
use sake_ssa::ir::{Block, Stop};
use sake_ssa::simplify::simplify;

use super::harness::length;
use super::smt::simplify_is_equivalent;

/// 番地から、多くてこの数の命令を持ち上げる関数。
pub(super) type Lift<M> = fn(&mut Flat, u64, BlockLimit) -> Block<M>;

/// 種 `seed` から、持ち上げる命令が最大 `count` 個の場合を作る ([`sake_harness::wide::case`])。
pub(super) fn case<M: Guest<Cpu: Reference>>(lift: Lift<M>, seed: u64, count: usize) -> Case<M::Cpu> {
    sake_harness::wide::case(seed, count, |ram, pc| {
        let block = lift(ram, pc, BlockLimit::ONE);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    })
}

/// ブロックを実行して、参照実行器と比べる。参照の結果を返す。
fn compare<M: Guest<Cpu: Reference>>(name: &str, block: &Block<M>, case: &Case<M::Cpu>) -> Ran<M::Cpu> {
    let mut got_ram = case.ram.clone();
    let got = eval_watched(block, &case.cpu, &mut got_ram, |_| false).unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
    let mut expected_ram = case.ram.clone();
    let sake_harness::wide::Ran { steps, cpu, left, rewritten } = reference(&case.cpu, &mut expected_ram, got.steps, (block.start, block.end));
    assert!(!left && (got.left || got.rewritten || got.steps == block.steps.len()), "{name}: 止まり方が違う (参照 {steps} 個 {left}、ブロック {got:?})");
    // 途中で止まったら、次の命令は、完了しないか、参照実行器へ戻してよいもの。
    let expected = Ran { steps, cpu, left: got.left, rewritten };
    assert!(!got.left || cpu.declines(&mut expected_ram.clone()) || !{ cpu }.step(&mut expected_ram.clone()), "{name}: 完了する命令の前で止まった {}", cpu.shown());
    assert!(
        expected == got && expected_ram == got_ram,
        "{name}: 入口 {}\n参照 {} {left} {rewritten} {}\nブロック {} {} {} {}\nメモリの一致 {}\n命令のバイト {:x?}",
        case.cpu.shown(),
        steps,
        expected.cpu.shown(),
        got.steps,
        got.left,
        got.rewritten,
        got.cpu.shown(),
        expected_ram == got_ram,
        case.ram.bytes[..case.len].chunks(4).collect::<Vec<_>>(),
    );
    expected
}

/// 種 `seed` の場合を持ち上げたブロックと、その変換が参照実行器と同じに動く。持ち上げたブロックと、簡約したブロックと、結果。
pub(super) fn rewrites_match<M: Guest<Cpu: Reference>>(lift: Lift<M>, seed: u64, case: &Case<M::Cpu>) -> (Block<M>, Block<M>, Ran<M::Cpu>) {
    let block = lift(&mut case.ram.clone(), CODE, BlockLimit::MAX);
    assert!(block.well_formed(), "種 {seed}: 約束が成り立たない");
    let ran = compare(&format!("種 {seed} (持ち上げ)"), &block, case);
    let simple = simplify(&block);
    assert!(simple.well_formed(), "種 {seed}: 簡約で約束が崩れた");
    assert!(simplify(&simple) == simple, "種 {seed}: 二度目の簡約でブロックが変わった");
    compare(&format!("種 {seed} (簡約)"), &simple, case);
    let deduped = simplify(&dedupe_loads(&simple));
    compare(&format!("種 {seed} (重複ロードの削減)"), &deduped, case);
    (block, simple, ran)
}

/// 種の範囲の場合を試し、完了した命令を `seen` へ渡す。(持ち上げた値の数, 簡約した後の値の数, 完了した命令, 途中で止まった・
/// 書き換えた・分岐で終わったブロックの数)。
pub(super) fn sweep<M: Guest<Cpu: Reference>>(lift: Lift<M>, seeds: core::ops::Range<u64>, length: impl Fn(u64) -> usize, mut seen: impl FnMut(&Case<M::Cpu>, usize)) -> [usize; 6] {
    let mut tally = [0usize; 6];
    for seed in seeds {
        let case = case(lift, seed, length(seed));
        let (block, simple, ran) = rewrites_match(lift, seed, &case);
        let counts = [block.nodes.len(), simple.nodes.len(), ran.steps, usize::from(ran.left), usize::from(ran.rewritten), usize::from(block.stop == Stop::Branch)];
        tally.iter_mut().zip(counts).for_each(|(sum, count)| *sum = sum.strict_add(count));
        seen(&case, ran.steps);
    }
    tally
}

/// 100 個の種の無作為な命令の列のブロックで、簡約の前後は全ての入口の状態で同値である。
pub(super) fn random_blocks_simplify<M: Guest<Cpu: Reference>>(lift: Lift<M>) {
    simplify_is_equivalent(0..100, |seed| {
        let case = case(lift, seed.wrapping_add(10_000), length(seed, 12));
        lift(&mut case.ram.clone(), CODE, BlockLimit::MAX)
    });
}
