//! 翻訳の検証: 簡約の前後のブロックが同値であることを z3 で確かめる。

use sake_cpu::exec::BlockLimit;
use sake_cpu::{Flags, Width};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Bin, Block, Effect, EffectId, Node, State, Step, Stop, Un, Value, Wide};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::{equivalence, linear_equivalence, outcome};

use super::harness::{CODE, Rng, case, sse_case, stack_case, z3};

/// 全ての問いが `unsat` (同値) と答えられる。
fn all_equivalent(pairs: &[(String, Block, Block)]) {
    let queries: Vec<String> = pairs.iter().map(|(_, a, b)| equivalence(a, b).unwrap()).collect();
    let answers = z3(&queries);
    assert_eq!(answers.len(), pairs.len(), "z3 の答えの数: {answers:?}");
    for ((name, _, _), answer) in pairs.iter().zip(&answers) {
        assert_eq!(answer, "unsat", "{name}: 簡約の前後が同値でない");
    }
}

/// 無作為な命令の列のブロックで、簡約の前後は同値である。
#[test]
fn simplify_is_equivalent_on_random_blocks() {
    let pairs: Vec<(String, Block, Block)> = (0..100u64)
        .map(|seed| {
            let case = case(seed.wrapping_add(10_000), 1usize.wrapping_add(usize::try_from(seed % 16).unwrap()));
            let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
            let simple = simplify(&block);
            (format!("種 {seed}"), block, simple)
        })
        .collect();
    all_equivalent(&pairs);
}

/// SSE の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる。
#[test]
fn simplify_and_dedupe_are_equivalent_on_sse_blocks() {
    rewrites_hold(0..100, |seed| sse_case(seed.wrapping_add(50_000), 1usize.wrapping_add(usize::try_from(seed % 10).unwrap())).ram);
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
        if let Some(at) = find(|effect| matches!(effect, Effect::XmmLoad { .. })) {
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
    let queries: Vec<String> = pairs.iter().map(|(_, a, b)| outcome(a, b).unwrap()).collect();
    let answers = z3(&queries);
    assert_eq!(answers.len(), pairs.len(), "z3 の答えの数: {answers:?}");
    for ((name, _, _), answer) in pairs.iter().zip(&answers) {
        assert_eq!(answer, "unsat", "{name}: 重複ロードの削減の前後が同じ結果にならない");
    }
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

/// 一つの命令で、全てのレジスタ・EFLAGS・EIP を値 `value` にするブロック。
fn constant_block(nodes: Vec<Node>, value: Value) -> Block {
    let after = State { regs: [value; 8], flags: value, eip: value };
    Block { start: CODE, end: CODE, nodes, effects: Vec::new(), steps: vec![Step { first: 0, end: 0, after, atomicity: sake_cpu::inst::Atomicity::Plain, lazy: None }], stop: Stop::Branch }
}

/// 問いの式の意味は実行 (Bin::apply、Un::apply、選択) と同じである: 定数の演算と、その値の定数は同値で、
/// 1 違う定数は同値でない。
#[test]
fn smt_operations_mean_what_eval_computes() {
    let mut rng = Rng::new(3);
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for round in 0..40u32 {
        for op in Bin::ALL {
            let a = rng.word();
            // シフトの量が 32 以上の場合も含める。
            let b = if round % 4 == 0 { u32::try_from(rng.below(64)).unwrap() } else { rng.word() };
            let result = op.apply(a, b);
            let computed = constant_block(vec![Node::Const(a), Node::Const(b), Node::Bin(op, Value(0), Value(1))], Value(2));
            for (value, answer) in [(result, "unsat"), (result.wrapping_add(1), "sat")] {
                queries.push(equivalence(&computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
                expected.push(format!("{op:?} {a:#x} {b:#x} = {value:#x}: {answer}"));
            }
        }
        for op in Un::ALL {
            // 0 と、上下に 0 のビットが 0 から 32 個続く値。
            let by = u32::try_from(rng.below(33)).unwrap();
            let a = if round % 2 == 0 { rng.word().checked_shl(by).unwrap_or(0) } else { rng.word().checked_shr(by).unwrap_or(0) };
            let result = op.apply(a);
            let computed = constant_block(vec![Node::Const(a), Node::Un(op, Value(0))], Value(1));
            for (value, answer) in [(result, "unsat"), (result.wrapping_add(1), "sat")] {
                queries.push(equivalence(&computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
                expected.push(format!("{op:?} {a:#x} = {value:#x}: {answer}"));
            }
        }
        for op in Wide::ALL {
            // 0 で割る、商が収まらない (上位が除数以上、-2^63 / -1)、収まる (上位が小さい) 場合を回す。
            let (hi, lo, divisor) = match round % 5 {
                0 => (rng.word(), rng.word(), 0),
                1 => (0x8000_0000, 0, u32::MAX),
                2 => (rng.word() >> 16, rng.word(), rng.word() | 0x1_0000),
                3 => (u32::MAX, rng.word() | 0x8000_0000, rng.word() | 1),
                _ => (rng.word(), rng.word(), rng.word()),
            };
            let result = op.apply(hi, lo, divisor);
            let computed = constant_block(vec![Node::Const(hi), Node::Const(lo), Node::Const(divisor), Node::Wide(op, Value(0), Value(1), Value(2))], Value(3));
            for (value, answer) in [(result, "unsat"), (result.wrapping_add(1), "sat")] {
                queries.push(equivalence(&computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
                expected.push(format!("{op:?} {hi:#x}:{lo:#x} / {divisor:#x} = {value:#x}: {answer}"));
            }
        }
        let (c, a, b) = (u32::try_from(rng.below(2)).unwrap(), rng.word(), rng.word());
        let picked = if c != 0 { a } else { b };
        let select = constant_block(vec![Node::Const(c), Node::Const(a), Node::Const(b), Node::Select(Value(0), Value(1), Value(2))], Value(3));
        queries.push(equivalence(&select, &constant_block(vec![Node::Const(picked)], Value(0))).unwrap());
        expected.push(format!("select {c} {a:#x} {b:#x}: unsat"));
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), expected.len());
    for (answer, expected) in answers.iter().zip(&expected) {
        assert!(expected.ends_with(answer.as_str()), "{expected} のはずが {answer}");
    }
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


/// 右シフトの簡約: `(y << c) >> c` は `y` が左へ溢れないときだけ `y` に、`((x & !b) | (y << c)) >> c & k` は
/// `y` の側だけに縮む。溢れる場合も含めて簡約の前後は同値で、溢れないときはシフトが残らない。
#[test]
fn shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows() {
    let mut rng = Rng::new(7);
    let mut pairs = Vec::new();
    let eax = Node::Input(sake_ssa::ir::Input::Reg(sake_cpu::Reg::Eax));
    let ecx = Node::Input(sake_ssa::ir::Input::Reg(sake_cpu::Reg::Ecx));
    for round in 0..64u32 {
        let c = u32::try_from(rng.below(32)).unwrap();
        // 上に 0 が c - 1・c・c + 1 個並ぶ値 (溢れる境目の両側)。
        let zeros = match round % 3 {
            0 => c.saturating_sub(1),
            1 => c,
            _ => c.saturating_add(1).min(31),
        };
        let m = (rng.word() | 0x8000_0000).wrapping_shr(zeros) | 1;
        let fits = m.leading_zeros() >= c;
        // (eax & m) << c >> c
        let back = constant_block(
            vec![eax, Node::Const(m), Node::Bin(Bin::And, Value(0), Value(1)), Node::Const(c), Node::Bin(Bin::Shl, Value(2), Value(3)), Node::Bin(Bin::Shr, Value(4), Value(3))],
            Value(5),
        );
        // フラグの合成と同じ形: eax の c 番目のビットを ecx の最下位ビットで置き換え、それを右シフトで読む。
        let bit = 1u32.wrapping_shl(c);
        let field = constant_block(
            vec![
                eax,
                ecx,
                Node::Const(1),
                Node::Bin(Bin::And, Value(1), Value(2)),
                Node::Const(c),
                Node::Bin(Bin::Shl, Value(3), Value(4)),
                Node::Const(!bit),
                Node::Bin(Bin::And, Value(0), Value(6)),
                Node::Bin(Bin::Or, Value(7), Value(5)),
                Node::Bin(Bin::Shr, Value(8), Value(4)),
                Node::Bin(Bin::And, Value(9), Value(2)),
            ],
            Value(10),
        );
        for (name, block, gone) in [("戻すシフト", back, fits), ("欄の読み出し", field, true)] {
            let simple = simplify(&block);
            let shifts = simple.nodes.iter().filter(|node| matches!(node, Node::Bin(Bin::Shl | Bin::Shr, ..))).count();
            assert_eq!(shifts == 0, gone, "{name} {round}: c={c} m={m:#x} {:?}", simple.nodes);
            pairs.push((format!("{name} {round} c={c} m={m:#x}"), block, simple));
        }
    }
    all_equivalent(&pairs);
}

/// 定数で割る、被除数が 32 ビットに収まる割り算 (符号なしは上位 0、符号つきは上位が下位の符号の続き) を `op` で問う
/// ブロック: 入口の EAX を被除数にする。
fn narrow_division(op: Wide, divisor: u32) -> Block {
    let eax = Node::Input(sake_ssa::ir::Input::Reg(sake_cpu::Reg::Eax));
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    let hi = if signed { Node::Bin(Bin::Sar, Value(0), Value(1)) } else { Node::Const(0) };
    constant_block(vec![eax, Node::Const(31), hi, Node::Const(divisor), Node::Wide(op, Value(2), Value(0), Value(3))], Value(4))
}

/// CDQ の形 `0 - ((x >> 31) & 1)` (と `0 - (x >> 31)`) は、簡約で `x` の 31 の算術シフトになり、前後は同値。
/// 31 でない量の論理シフトは置き換えない。
#[test]
fn a_negated_sign_bit_is_an_arithmetic_shift() {
    let eax = Node::Input(sake_ssa::ir::Input::Reg(sake_cpu::Reg::Eax));
    let mut pairs = Vec::new();
    for (shift, masked) in [(31u32, true), (31, false), (63, false), (30, false), (30, true)] {
        let mut nodes = vec![eax, Node::Const(shift), Node::Bin(Bin::Shr, Value(0), Value(1)), Node::Const(1), Node::Bin(Bin::And, Value(2), Value(3)), Node::Const(0)];
        let sign = if masked { Value(4) } else { Value(2) };
        nodes.push(Node::Bin(Bin::Sub, Value(5), sign));
        let block = constant_block(nodes, Value(6));
        let simple = simplify(&block);
        let sar = simple.nodes.iter().any(|node| matches!(node, Node::Bin(Bin::Sar, ..)));
        assert_eq!(sar, shift % 32 == 31, "{shift} {masked}: {:?}", simple.nodes);
        pairs.push((format!("{shift} {masked}"), block, simple));
    }
    all_equivalent(&pairs);
}

/// 商のブロック `block` (statepoint の値が商、入口の EAX が被除数) に、余り `EAX - 商 × divisor` を足したブロック。
fn then_remainder(block: &Block, divisor: u32) -> Block {
    let mut block = block.clone();
    let eax = Node::Input(sake_ssa::ir::Input::Reg(sake_cpu::Reg::Eax));
    let n = Value(u32::try_from(block.nodes.iter().position(|node| *node == eax).unwrap()).unwrap());
    let quotient = block.steps[0].after.flags;
    let at = u32::try_from(block.nodes.len()).unwrap();
    block.nodes.extend([Node::Const(divisor), Node::Bin(Bin::Mul, quotient, Value(at)), Node::Bin(Bin::Sub, n, Value(at.wrapping_add(1)))]);
    let remainder = Value(at.wrapping_add(2));
    let after = State { regs: [remainder; 8], flags: remainder, eip: remainder };
    block.steps[0].after = after;
    block
}

/// 定数で割る DIV・IDIV (被除数が 32 ビットに収まる形) は、簡約で掛け算とシフトになり (割り算が残らない)、どの
/// 被除数でも割り算と同じ値になる: 境目と無作為な被除数を実行して比べ、一部の除数は z3 で全ての被除数について
/// 確かめる。0 で割るものと、符号つきで -1 で割るもの (-2^31 / -1 が #DE) は割り算のまま残る。
#[test]
fn constant_divisions_become_multiplications() {
    let mut rng = Rng::new(11);
    let edges = [0u32, 1, 2, 3, 7, 10, 100, 641, 1000, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x7FFF_FFFE, 0x7FFF_FFFF, 0x8000_0000, 0x8000_0001, 0xFFFF_FFFE, 0xFFFF_FFFF];
    let mut divisors: Vec<u32> = (0..=64u32).chain(edges).collect();
    for _ in 0..64 {
        divisors.push(rng.word() >> rng.below(32));
        divisors.push(rng.word() >> rng.below(32) | 0x8000_0000);
    }
    divisors.extend((1..=64u32).map(u32::wrapping_neg));
    let mut pairs = Vec::new();
    for divisor in divisors.iter().copied() {
        for op in Wide::ALL {
            let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
            let block = narrow_division(op, divisor);
            let simple = simplify(&block);
            let kept = divisor == 0 || (signed && divisor == u32::MAX);
            let divides = simple.nodes.iter().any(|node| matches!(node, Node::Wide(..)));
            assert_eq!(divides, kept, "{op:?} {divisor:#x}: {:?}", simple.nodes);
            for round in 0..256 {
                let n = match round {
                    0..19 => edges[round],
                    19..38 => edges[round - 19].wrapping_neg(),
                    _ => rng.word(),
                };
                let hi = if signed { (n.cast_signed() >> 31).cast_unsigned() } else { 0 };
                let mut cpu = sake_cpu::Cpu::new(CODE);
                cpu.set_reg(sake_cpu::Reg::Eax, n);
                let ran = sake_ssa::eval::eval(&simple, &cpu, &mut sake_harness::Code { base: CODE, bytes: &[] }).unwrap();
                assert_eq!(ran.cpu.reg(sake_cpu::Reg::Eax), op.apply(hi, n, divisor), "{op:?} {n:#x} / {divisor:#x}");
            }
            // z3 で全ての被除数について確かめる (定数を掛け・割るだけなので整数の線形算術の問いにする)。余りは、
            // 置き換えた式が「被除数 - 置き換えた商 × 除数」であることを確かめ、商の同値と合わせて示す (余りの
            // 定義は被除数 - 商 × 除数そのもの)。余りの式を元の割り算と直に比べる問いは、符号つきで 10 秒を超える。
            let quotient = match op {
                Wide::RemU => Some(Wide::DivU),
                Wide::RemS => Some(Wide::DivS),
                Wide::DivU | Wide::DivS | Wide::OverU | Wide::OverS => None,
            };
            match quotient {
                Some(div) if !kept => {
                    pairs.push((format!("{op:?} {divisor:#x}"), simple, then_remainder(&simplify(&narrow_division(div, divisor)), divisor)));
                }
                Some(_) | None => pairs.push((format!("{op:?} {divisor:#x}"), block, simple)),
            }
        }
    }
    let queries: Vec<String> = pairs.iter().map(|(_, a, b)| linear_equivalence(a, b).unwrap()).collect();
    let answers = z3(&queries);
    assert_eq!(answers.len(), pairs.len(), "z3 の答えの数: {answers:?}");
    for ((name, _, _), answer) in pairs.iter().zip(&answers) {
        assert_eq!(answer, "unsat", "{name}: 割り算と置き換えた式が同値でない");
    }
    // 問いは誤りを見つける: 掛ける数を 1 ずらした式は、どの除数でも同値でない。
    let mut wrong = Vec::new();
    for divisor in [3u32, 7, 10, 641, 1000, 0x7FFF_FFFF] {
        let block = narrow_division(Wide::DivU, divisor);
        let mut simple = simplify(&block);
        let magic = sake_ssa::simplify::unsigned_magic(divisor).unwrap();
        let at = simple.nodes.iter().position(|node| *node == Node::Const(magic.multiplier)).unwrap();
        simple.nodes[at] = Node::Const(magic.multiplier.wrapping_sub(1));
        wrong.push(linear_equivalence(&block, &simple).unwrap());
    }
    assert!(z3(&wrong).iter().all(|answer| answer == "sat"), "掛ける数をずらした式を同値と答えた");
}
