//! x87 の翻訳の検証: 持ち上げた x87 の命令の列のブロックで、簡約・重複ロードの削減の前後が同じ結果になり、x87 の模型つきの問いが
//! 違いを見逃さない。

use sake_cpu::exec::BlockLimit;
use sake_ssa::ir::{Block, Effect, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use super::harness::{CODE, x87_case};
use super::smt::{rewrites_hold, wrong_transformations_are_found};

/// x87 の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる。
#[test]
fn simplify_and_dedupe_are_equivalent_on_x87_blocks() {
    rewrites_hold(0..100, |seed| x87_case(seed.wrapping_add(70_000), 1usize.wrapping_add(usize::try_from(seed % 12).unwrap())).ram);
}

/// x87 の模型つきの問いは違いを見逃さない: x87 の命令の番地 (どの命令か) を変えた、読んだ値の欄を入れ替えた、書く番地を
/// 変えたブロックは、同じ結果にならない。
#[test]
fn outcome_finds_a_wrong_x87_transformation() {
    let kinds = wrong_transformations_are_found(0..60, |seed| simplify(&lift(&mut x87_case(seed.wrapping_add(80_000), 8).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        let find = |wanted: fn(&Effect) -> bool| block.effects.iter().position(wanted);
        let mut push = |what: &'static str, changed: Block| {
            if changed.well_formed() && changed != *block {
                found(what, changed);
            }
        };
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(_))) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.at ^= 1;
            }
            push("x87 の命令を変える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(step) if step.src[0] != step.src[1])) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.src.swap(0, 1);
            }
            push("読んだ値の欄を入れ替える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(step) if step.writes())) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.addr = Value(0);
            }
            push("書く番地を変える", changed);
        }
    });
    assert_eq!(kinds.len(), 3, "崩し方が全て現れない: {kinds:?}");
}
