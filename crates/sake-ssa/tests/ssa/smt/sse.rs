//! SSE の誤った変換を見つける試験。

use sake_cpu::exec::BlockLimit;
use sake_ssa::ir::{Block, Effect, Node};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use crate::harness::{CODE, sse_case};
use super::{wrong_transformations_are_found};

/// XMM の模型つきの問いは違いを見逃さない: XMM の欄の書き込みの書く先を変えた、浮動小数点の作用の書く XMM を
/// 変えた、広い読み出しの欄を変えたブロックは、同じ結果にならない。崩すのは最初の例外の作用 (揃っていない番地の #GP) より
/// 前の作用だけ: 例外の条件どうしが両立しない (二つの番地が共に 16 の倍数にはなれない) と、後の命令には届かず違いが
/// 現れない。200 個の種を 25 個ずつに分け、各組で四つの崩し方を確かめる。
#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_0() {
    wrong_sse_transformations_are_found(0..25);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_1() {
    wrong_sse_transformations_are_found(25..50);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_2() {
    wrong_sse_transformations_are_found(50..75);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_3() {
    wrong_sse_transformations_are_found(75..100);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_4() {
    wrong_sse_transformations_are_found(100..125);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_5() {
    wrong_sse_transformations_are_found(125..150);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_6() {
    wrong_sse_transformations_are_found(150..175);
}

#[test]
pub(super) fn outcome_finds_a_wrong_sse_transformation_in_shard_7() {
    wrong_sse_transformations_are_found(175..200);
}

/// 種 `seeds` の SSE のブロックで、四つの崩し方が全て現れ、全て見つかる。
pub(super) fn wrong_sse_transformations_are_found(seeds: core::ops::Range<u64>) {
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
