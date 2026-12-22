//! 翻訳の検証: 簡約の前後のブロックが同値であることを z3 で確かめる。

use sake_cpu::exec::BlockLimit;
use sake_cpu::{Flags, Width};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Bin, Block, Effect, EffectId, Node, Value};
use sake_ssa::isa::Isa;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::{equivalence, outcome};

use super::harness::{CODE, case, length, sse_case, stack_case, z3};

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

/// XMM の模型つきの問いは違いを見逃さない: XMM の欄の書き込みの書く先を変えた、浮動小数点の作用の書く XMM を
/// 変えた、広い読み出しの欄を変えたブロックは、同じ結果にならない。崩すのは最初の例外の作用 (揃っていない番地の #GP) より
/// 前の作用だけ: 例外の条件どうしが両立しない (二つの番地が共に 16 の倍数にはなれない) と、後の命令には届かず違いが
/// 現れない。200 個の種を 25 個ずつに分け、各組で四つの崩し方を確かめる。
#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_0() {
    wrong_sse_transformations_are_found(0..25);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_1() {
    wrong_sse_transformations_are_found(25..50);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_2() {
    wrong_sse_transformations_are_found(50..75);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_3() {
    wrong_sse_transformations_are_found(75..100);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_4() {
    wrong_sse_transformations_are_found(100..125);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_5() {
    wrong_sse_transformations_are_found(125..150);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_6() {
    wrong_sse_transformations_are_found(150..175);
}

#[test]
fn outcome_finds_a_wrong_sse_transformation_in_shard_7() {
    wrong_sse_transformations_are_found(175..200);
}

/// 種 `seeds` の SSE のブロックで、四つの崩し方が全て現れ、全て見つかる。
fn wrong_sse_transformations_are_found(seeds: core::ops::Range<u64>) {
    use sake_ssa::ir::Float;
    let kinds = wrong_transformations_are_found(seeds, |seed| simplify(&lift(&mut sse_case(seed.wrapping_add(60_000), 6).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        let reachable = block.effects.iter().position(|effect| matches!(effect, Effect::Trap { .. })).unwrap_or(block.effects.len());
        let find = |wanted: fn(&Effect) -> bool| block.effects.iter().take(reachable).position(wanted);
        let mut push = |what: &'static str, changed: Block| {
            // 書き換えても同じ (同じ XMM の間の移動など) か、作用の順の約束を外すなら問わない。
            if changed.well_formed() && changed != *block {
                found(what, changed);
            }
        };
        if let Some(at) = find(|effect| matches!(effect, Effect::XmmStore { .. })) {
            let mut changed = block.clone();
            if let Effect::XmmStore { xmm, .. } = &mut changed.effects[at] {
                *xmm ^= 1;
            }
            push("XMM の書く先を変える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::Float(Float::Scalar { .. } | Float::FromInt { .. }))) {
            let mut changed = block.clone();
            if let Effect::Float(Float::Scalar { dst, .. } | Float::FromInt { dst, .. }) = &mut changed.effects[at] {
                *dst ^= 1;
            }
            push("浮動小数点の作用の XMM を変える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::LoadLane { .. })) {
            let mut changed = block.clone();
            if let Effect::LoadLane { lane, .. } = &mut changed.effects[at] {
                *lane ^= 1;
            }
            push("広い読み出しの欄を変える", changed);
        }
        // 誰も値を使わない読み出し (欄の外へずらすシフトなど) は、読む XMM を変えても結果が同じなので選ばない。
        let used = |at: usize| block.nodes.iter().any(|node| matches!(node, Node::Load(k) if k.index() == at));
        if let Some(at) = block.effects.iter().take(reachable).enumerate().position(|(at, effect)| matches!(effect, Effect::XmmLoad { .. }) && used(at)) {
            let mut changed = block.clone();
            if let Effect::XmmLoad { xmm, .. } = &mut changed.effects[at] {
                *xmm ^= 1;
            }
            push("XMM の読む欄を変える", changed);
        }
    });
    assert_eq!(kinds.len(), 4, "崩し方が全て現れない: {kinds:?}");
}

/// 種 `seeds` ごとに `block_of` のブロックを作り、同じブロックどうしは同じ結果 (unsat)、`mutate` が `found` へ渡す
/// 崩したブロックは違う結果 (sat) になることを z3 で確かめ、現れた崩し方を返す。
pub(super) fn wrong_transformations_are_found(seeds: core::ops::Range<u64>, block_of: impl Fn(u64) -> Block, mutate: impl Fn(&Block, &mut dyn FnMut(&'static str, Block))) -> std::collections::BTreeSet<&'static str> {
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    let mut kinds = std::collections::BTreeSet::new();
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

fn u16_at(image: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(image[at..at.checked_add(2).unwrap()].try_into().unwrap()))
}

fn u32_at(image: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(image[at..at.checked_add(4).unwrap()].try_into().unwrap())
}

/// PE の .text の (アドレス、内容)。
fn text(image: &[u8]) -> sake_harness::Code<'_> {
    let pe = usize::try_from(u32_at(image, 0x3C)).unwrap();
    let sections = u16_at(image, pe.checked_add(6).unwrap());
    let optional = u16_at(image, pe.checked_add(20).unwrap());
    let image_base = u32_at(image, pe.checked_add(24 + 28).unwrap());
    let table = pe.checked_add(24).unwrap().checked_add(optional).unwrap();
    for index in 0..sections {
        let at = table.checked_add(index.checked_mul(40).unwrap()).unwrap();
        if &image[at..at.checked_add(5).unwrap()] == b".text" {
            let rva = u32_at(image, at.checked_add(12).unwrap());
            let size = usize::try_from(u32_at(image, at.checked_add(16).unwrap())).unwrap();
            let raw = usize::try_from(u32_at(image, at.checked_add(20).unwrap())).unwrap();
            let bytes = &image[raw..raw.checked_add(size).unwrap()];
            return sake_harness::Code { base: image_base.checked_add(rva).unwrap(), bytes };
        }
    }
    panic!(".text が無い");
}

/// 試験用の実行ファイルのコードを先頭から区切ったブロック (ブロックの次の命令から次のブロック) のうち、
/// 二つ以上の命令のもの。
fn guest_blocks() -> Vec<(String, Block)> {
    let mut blocks = Vec::new();
    for (name, image) in [("headless", sake_testkit::HEADLESS), ("gdi", sake_testkit::GDI), ("ddraw", sake_testkit::DDRAW)] {
        let mut text = text(image);
        let end = text.base.checked_add(u32::try_from(text.bytes.len()).unwrap()).unwrap();
        let mut at = text.base;
        while at < end {
            let block = lift(&mut text, at, None, BlockLimit::MAX);
            // 次のブロックは、このブロックの後の命令 (持ち上げなかった命令は飛ばす) から。
            let mut next = at;
            for _ in 0..block.steps.len().max(1) {
                next = match sake_cpu::exec::fetch_decode(&mut text, next) {
                    Ok(inst) => next.checked_add(u32::from(inst.len)).unwrap(),
                    Err(_) => next.checked_add(1).unwrap(),
                };
            }
            if block.steps.len() > 1 {
                blocks.push((format!("{name} {at:#x}"), block));
            }
            at = next;
        }
    }
    blocks
}

/// 試験用の実行ファイルのコードのブロックで、簡約の前後は同値である。
#[test]
fn simplify_is_equivalent_on_guest_code() {
    let pairs: Vec<(String, Block, Block)> = guest_blocks().into_iter().map(|(name, block)| {
        let simple = simplify(&block);
        (name, block, simple)
    }).collect();
    assert!(pairs.len() > 300, "ブロックが {} 個しか無い", pairs.len());
    all_equivalent(&pairs);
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
        let flags = wrong.steps[last].after.flags;
        let carry = Value(u32::try_from(wrong.nodes.len()).unwrap());
        wrong.nodes.push(Node::Const(Flags::CF));
        wrong.nodes.push(Node::Bin(Bin::Xor, flags, carry));
        wrong.steps[last].after.flags = Value(carry.0.checked_add(1).unwrap());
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


