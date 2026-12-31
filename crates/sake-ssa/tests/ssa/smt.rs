//! 翻訳の検証: 簡約の前後のブロックが同値であることを z3 で確かめる。

use sake_cpu::exec::BlockLimit;
use sake_cpu::{Flags, Width};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Bin, Block, Effect, EffectId, Node, Value};
use sake_ssa::isa::Isa;
use sake_ssa::lift::lift;
use sake_ssa::simplify::{simplify, simplify_dedupe_owned_recycling};
use sake_ssa::smt::{equivalence, outcome};

use super::harness::{CODE, case, length, sse_case, stack_case, z3};

mod flags;
mod sse;
mod guest;

/// 組ごとに問い `query` を作り、全ての問いが `unsat` と答えられる (違えば組の名前と `broken` を書く)。
pub(super) fn all_unsat<M: Isa, E: core::fmt::Debug>(pairs: &[(String, Block<M>, Block<M>)], query: fn(&Block<M>, &Block<M>) -> Result<String, E>, broken: &str) {
    let queries: Vec<String> = pairs.iter().map(|(_, a, b)| query(a, b).unwrap()).collect();
    let answers = z3(&queries);
    assert_eq!(answers.len(), pairs.len(), "z3 の答えの数: {answers:?}");
    for ((name, _, _), answer) in pairs.iter().zip(&answers) {
        assert_eq!(answer, "unsat", "{name}: {broken}");
    }
}

/// 全ての問いが `unsat` (同値) と答えられる。
pub(super) fn all_equivalent<M: Isa>(pairs: &[(String, Block<M>, Block<M>)]) {
    all_unsat(pairs, equivalence, "簡約の前後が同値でない");
}

/// 種 `seeds` ごとに `block_of` が作るブロックの、簡約の前後は同値である。
pub(super) fn simplify_is_equivalent<M: Isa>(seeds: core::ops::Range<u64>, block_of: impl Fn(u64) -> Block<M>) {
    let pairs: Vec<(String, Block<M>, Block<M>)> = seeds
        .map(|seed| {
            let block = block_of(seed);
            let simple = simplify(&block);
            (format!("種 {seed}"), block, simple)
        })
        .collect();
    all_equivalent(&pairs);
}

/// 無作為な命令の列のブロックで、簡約の前後は同値である。
#[test]
fn simplify_is_equivalent_on_random_blocks() {
    simplify_is_equivalent(0..100, |seed| {
        let case = case(seed.wrapping_add(10_000), length(seed, 16));
        lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX)
    });
}

/// SSE の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる。
#[test]
fn simplify_and_dedupe_are_equivalent_on_sse_blocks() {
    rewrites_hold(0..100, |seed| sse_case(seed.wrapping_add(50_000), length(seed, 10)).ram);
}

/// 種 `seeds` の命令の列 (`ram_of` の命令の領域) を持ち上げたブロックで、簡約の前後は同値であり、重複ロードの削減の
/// 前後は同じ結果になる。
pub(super) fn rewrites_hold(seeds: core::ops::Range<u64>, ram_of: impl Fn(u64) -> super::harness::Ram) {
    let mut simplified = Vec::new();
    let mut deduped = Vec::new();
    for seed in seeds {
        let block = lift(&mut ram_of(seed), CODE, None, BlockLimit::MAX);
        let simple = simplify(&block);
        deduped.push((format!("種 {seed}"), simple.clone(), dedupe_loads(&simple)));
        simplified.push((format!("種 {seed}"), block, simple));
    }
    all_equivalent(&simplified);
    all_same_outcome(&deduped, 0);
}

/// 種 `seeds` ごとに `block_of` のブロックを作り、同じブロックどうしは同じ結果 (unsat)、`mutate` が `found` へ渡す
/// 崩したブロックは違う結果 (sat) になることを z3 で確かめ、現れた崩し方を返す。
pub(super) fn wrong_transformations_are_found(seeds: core::ops::Range<u64>, block_of: impl Fn(u64) -> Block, mutate: impl Fn(&Block, &mut dyn FnMut(&'static str, Block))) -> sake_ordered::BTreeSet<&'static str> {
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    let mut kinds = sake_ordered::BTreeSet::new();
    for seed in seeds {
        let block = block_of(seed);
        queries.push(outcome(&block, &block).unwrap());
        expected.push((seed, "同じ", "unsat"));
        mutate(&block, &mut |what, changed| {
            assert!(changed.well_formed(), "種 {seed}: {what}");
            queries.push(outcome(&block, &changed).unwrap());
            expected.push((seed, what, "sat"));
            kinds.insert(what);
        });
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), expected.len());
    for (answer, (seed, what, expected)) in answers.iter().zip(&expected) {
        assert_eq!(answer, expected, "種 {seed}: {what}");
    }
    kinds
}

/// 全ての問い (メモリの模型つき) が `unsat` と答えられ、作用が `fewer` 個以上減る。
fn all_same_outcome(pairs: &[(String, Block, Block)], fewer: usize) {
    let removed: usize = pairs.iter().map(|(_, a, b)| a.effects.len().checked_sub(b.effects.len()).unwrap()).sum();
    assert!(removed >= fewer, "作用が {removed} 個しか減らない");
    all_unsat(pairs, outcome, "重複ロードの削減の前後が同じ結果にならない");
}

/// スタックの枠を読み書きするブロックで、重複ロードの削減の前後は同じ結果になる。
#[test]
fn dedupe_loads_is_equivalent_on_stack_blocks() {
    let pairs: Vec<(String, Block, Block)> = (0..150u64)
        .map(|seed| {
            let case = stack_case(seed.wrapping_add(30_000));
            let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
            let deduped = dedupe_loads(&block);
            (format!("種 {seed}"), block, deduped)
        })
        .collect();
    all_same_outcome(&pairs, 50);
}

/// スタックの枠を読み書きするブロックで、融合した簡約と重複ロードの削減の前後は同じ結果になる。
#[test]
fn fused_simplify_dedupe_is_equivalent_on_stack_blocks() {
    let mut pairs = Vec::new();
    for seed in 0..40u64 {
        let case = stack_case(seed.wrapping_add(90_000));
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        let (fused, _) = simplify_dedupe_owned_recycling(block.clone(), None);
        pairs.push((format!("種 {seed}"), block, fused));
    }
    all_same_outcome(&pairs, 10);
}

/// メモリの模型つきの問いは違いを見逃さない: 読み出しを定数にした、書き込みを除いた、書き込みの
/// 番地を変えたブロックは、同じ結果にならない。同じブロックどうしは同じ結果になる。
/// 20 個の種を 5 個ずつに分け、各組で三つの崩し方を確かめる。
#[test]
fn outcome_finds_a_wrong_transformation_in_shard_0() {
    wrong_memory_transformations_are_found(0..5);
}

#[test]
fn outcome_finds_a_wrong_transformation_in_shard_1() {
    wrong_memory_transformations_are_found(5..10);
}

#[test]
fn outcome_finds_a_wrong_transformation_in_shard_2() {
    wrong_memory_transformations_are_found(10..15);
}

#[test]
fn outcome_finds_a_wrong_transformation_in_shard_3() {
    wrong_memory_transformations_are_found(15..20);
}

/// 種 `seeds` のスタックを使うブロックで、三つの崩し方が全て現れ、全て見つかる。
fn wrong_memory_transformations_are_found(seeds: core::ops::Range<u64>) {
    let kinds = wrong_transformations_are_found(seeds, |seed| simplify(&lift(&mut stack_case(seed.wrapping_add(40_000)).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        // 最初の読み出しの値を 0 にする (読み出しの作用は残す)。
        if let Some(at) = block.nodes.iter().position(|node| matches!(node, Node::Load(_))) {
            let mut constant = block.clone();
            constant.nodes[at] = Node::Const(0);
            if constant.well_formed() {
                found("読み出しを定数に", constant);
            }
        }
        // 最初の書き込みを除く。
        if let Some(at) = block.effects.iter().position(|effect| matches!(effect, Effect::Store { .. })) {
            let mut dropped = block.clone();
            dropped.effects.remove(at);
            let at = u32::try_from(at).unwrap();
            for node in &mut dropped.nodes {
                if let Node::Load(EffectId(k)) = node && *k > at {
                    *k = k.wrapping_sub(1);
                }
            }
            for step in &mut dropped.steps {
                step.first = if step.first > at { step.first.wrapping_sub(1) } else { step.first };
                step.end = if step.end > at { step.end.wrapping_sub(1) } else { step.end };
            }
            found("書き込みを除く", dropped);
            // 書き込みの番地に 1 を足す。
            let mut moved = block.clone();
            let one = Value(u32::try_from(moved.nodes.len()).unwrap());
            moved.nodes.push(Node::Const(1));
            if let Effect::Store { addr, .. } = &mut moved.effects[usize::try_from(at).unwrap()] {
                moved.nodes.push(Node::Bin(Bin::Add, *addr, one));
                *addr = Value(one.0.wrapping_add(1));
            }
            found("書き込みの番地を変える", moved);
        }
    });
    assert_eq!(kinds.len(), 3, "崩し方が全て現れない: {kinds:?}");
}

/// 問いは違いを見逃さない: statepoint のフラグ・書き込む値・読み出しの幅を変えたブロックは、同値でない。
#[test]
fn smt_finds_a_wrong_transformation() {
    let mut queries = Vec::new();
    for seed in 0..60u64 {
        let case = case(seed.wrapping_add(20_000), 6);
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        let mut wrong = simplify(&block);
        let last = wrong.steps.len().checked_sub(1).unwrap();
        // 遅延形では statepoint の旗の欄は実際のフラグを表さない。演算の決めない DF を反転する。
        let (flags, bit) = match wrong.steps[last].lazy {
            Some(lazy) => (lazy.prior, Flags::DF),
            None => (wrong.steps[last].after.flags, Flags::CF),
        };
        let bit_value = Value(u32::try_from(wrong.nodes.len()).unwrap());
        wrong.nodes.push(Node::Const(bit));
        wrong.nodes.push(Node::Bin(Bin::Xor, flags, bit_value));
        let different = Value(bit_value.0.checked_add(1).unwrap());
        if let Some(lazy) = &mut wrong.steps[last].lazy {
            lazy.prior = different;
        } else {
            wrong.steps[last].after.flags = different;
        }
        queries.push(equivalence(&block, &wrong).unwrap());
        // 書き込む値の、幅の中の最下位ビットを変える。
        if let Some(at) = wrong.effects.iter().position(|effect| matches!(effect, Effect::Store { .. })) {
            let mut store = simplify(&block);
            let one = Value(u32::try_from(store.nodes.len()).unwrap());
            store.nodes.push(Node::Const(1));
            if let Effect::Store { value, .. } = &mut store.effects[at] {
                store.nodes.push(Node::Bin(Bin::Xor, *value, one));
                *value = Value(one.0.checked_add(1).unwrap());
            }
            queries.push(equivalence(&block, &store).unwrap());
        }
        let mut narrow = simplify(&block);
        if let Some(Effect::Load { width, .. }) = narrow.effects.first_mut() {
            *width = if *width == Width::W8 { Width::W16 } else { Width::W8 };
            assert!(equivalence(&block, &narrow).is_err(), "種 {seed}: 幅の違う作用を比べた");
        }
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), queries.len());
    assert!(answers.iter().all(|answer| answer == "sat"), "違いを見逃した: {answers:?}");
}
