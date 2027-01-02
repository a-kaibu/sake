//! 簡約と重複ロードの削減を、同じ共有の表で一度に行う。

use alloc::vec::Vec;

use crate::dedupe::{Removal, removal};
use crate::ir::{Block, EffectId, Lanes, Node, NodeOf, Step, Value};
use crate::isa::{Action, Isa, Statepoint};
use super::{Folded, fold, remap_refs, sweep};
use super::sweep::mapped_root;

/// ブロックの外から見える値を生きた値として控える。
fn live_roots_after<M: Isa>(block: &Block<M>, nodes: usize) -> Vec<bool> {
    let mut live = alloc::vec![false; nodes];
    for root in block.roots() {
        if let Some(slot) = live.get_mut(root.index()) {
            *slot = true;
        }
    }
    live
}

/// fold の表の節をブロックの節にし、辿れない値を除いて返す。
fn finish<M: Isa>(mut block: Block<M>, folded: Folded<M>, live: Vec<bool>) -> Block<M> {
    let Folded { table, map } = folded;
    // 共有の索引はもう引かない。作用と statepoint の新しい列を確保する前にその分を返す。
    drop(table.seen);
    block.nodes = table.nodes;
    sweep(block, map, live)
}

/// 元の作用 `effect` を残す読み出しの、付け直した後の値。`original` は fold の表にある読み出しの値。
fn load_target<M: Isa>(table: &mut super::Table<M::Word, M::Input, M::Lanes>, renumber: &crate::dedupe::Renumber, effect: usize, original: Value) -> Option<Value> {
    let id = EffectId::at(effect)?;
    let new = renumber.renumbered(id)?;
    if new == id { Some(original) } else { Some(table.add(Node::Load(new))) }
}

/// 三つの引数を付け替え、同じなら元の値を使う。
fn remap_three(map: &[Option<Value>], current: Value, args: [Value; 3], rebuild: impl FnOnce([Value; 3]) -> Value) -> Option<Value> {
    let [a, b, c] = args;
    let mapped = [map.get(a.index()).copied().flatten()?, map.get(b.index()).copied().flatten()?, map.get(c.index()).copied().flatten()?];
    Some(if mapped == args { current } else { rebuild(mapped) })
}

/// 除く読み出しの値を前の読み出しの値へ直接付け替え、残す作用の番号を付け直す。
///
/// 変わらない節は共有の表へもう一度入れない。除かれた読み出しを使う節と、その先の節だけを、既に共有した
/// 表へ残したまま簡約し直す。
fn incorporate<M: Isa>(table: &mut super::Table<M::Word, M::Input, M::Lanes>, effects: &[M::Effect], steps: &[Step<M>], removal: &Removal, load_node: impl Fn(usize) -> Option<Value>) -> Option<(Vec<M::Effect>, Vec<Step<M>>)> {
    let (same, renumber) = (&removal.same, &removal.renumber);
    let original_len = table.nodes.len();
    // 残す読み出しの値は、作用の番号を付け直す前に決めておく。番号の変わらない読み出しは元の節を使う。
    let mut load_targets = alloc::vec![None; effects.len()];
    for (effect, target) in load_targets.iter_mut().enumerate() {
        if same.get(effect).copied().flatten().is_some() {
            continue;
        }
        if let Some(original) = load_node(effect) {
            *target = Some(load_target::<M>(table, renumber, effect, original)?);
        }
    }

    // fold の節ごとの最後の値。読み出しは前の読み出しへ、式は付け替えた引数で簡約し直す。
    let mut final_map: Vec<Option<Value>> = alloc::vec![None; original_len];
    for at in 0..original_len {
        let node = table.nodes.get(at).copied()?;
        let current = Value::at(at)?;
        let value = match node {
            Node::Load(k) => match same.get(k.index()).copied().flatten() {
                Some(crate::dedupe::Same::Load(earlier)) => load_targets.get(earlier).copied().flatten()?,
                // 書き込みの値は、転送の連鎖 (書く値が転送した読み出しの値) も辿れるよう、写した後の値を引く。
                Some(crate::dedupe::Same::Stored(written)) => final_map.get(written.index()).copied().flatten()?,
                None => load_targets.get(k.index()).copied().flatten()?,
            },
            Node::Const(_) | Node::Input(_) => current,
            Node::Bin(op, a, b) => {
                let (a2, b2) = (final_map.get(a.index()).copied().flatten()?, final_map.get(b.index()).copied().flatten()?);
                if a2 == a && b2 == b { current } else { table.bin(op, a2, b2) }
            }
            Node::Un(op, a) => {
                let a2 = final_map.get(a.index()).copied().flatten()?;
                if a2 == a { current } else { table.un(op, a2) }
            }
            Node::Select(c, a, b) => remap_three(&final_map, current, [c, a, b], |[c, a, b]| table.select(c, a, b))?,
            Node::Wide(op, hi, lo, divisor) => remap_three(&final_map, current, [hi, lo, divisor], |[hi, lo, divisor]| table.wide(op, hi, lo, divisor))?,
            Node::Packed(op) => {
                let mut missing = false;
                let mut changed = false;
                let op2 = op.map(|value| if let Some(mapped) = final_map.get(value.index()).copied().flatten() {
                    changed |= mapped != value;
                    mapped
                } else {
                    missing = true;
                    value
                });
                if missing {
                    return None;
                }
                if changed { table.packed(op2) } else { current }
            }
        };
        *final_map.get_mut(at)? = Some(value);
    }
    if table.full {
        return None;
    }

    let mut missing = false;
    let mut root = |value: Value| {
        let Some(mapped) = final_map.get(value.index()).copied().flatten() else {
            // map の型は失敗を返せない。この値は外へ返さず、変換全体を None で拒む。
            missing = true;
            return value;
        };
        mapped
    };
    let mut new_effects = Vec::with_capacity(renumber.kept);
    for (k, effect) in effects.iter().enumerate() {
        if same.get(k).copied().flatten().is_some() {
            continue;
        }
        new_effects.push(effect.map(&mut root).renumber(|of| renumber.renumbered(of))?);
    }
    let mut new_steps = Vec::with_capacity(steps.len());
    for step in steps {
        new_steps.push(Step {
            first: renumber.kept_before(step.first)?,
            end: renumber.kept_before(step.end)?,
            after: step.after.map(&mut root),
            lazy: step.lazy.map(|lazy| lazy.map(&mut root)),
            ..*step
        });
    }
    (!missing).then_some((new_effects, new_steps))
}

/// 簡約と重複ロードの削減の途中。初めの簡約・重複の検査・残りの書き換えを、計測の段に分けられるようにする。
pub struct SimplifyDedupe<M: Isa> {
    block: Block<M>,
    folded: Option<Folded<M>>,
    live: Vec<bool>,
    loaded: Vec<Option<Value>>,
    removal: Option<Removal>,
}

impl<M: Isa> SimplifyDedupe<M> {
    /// 所有するブロックを初めの簡約 (畳み込み・恒等式・共有) まで進める。約束の成り立たないブロックは変えない。
    ///
    /// # 契約
    /// - 後: finish で簡約したブロックになる途中。置き換えた古い節の領域は recycle へ移す @test(recycled_nodes_do_not_change_lift_or_simplify)
    #[must_use]
    pub fn new(block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>) -> Self {
        Self::start(block, recycle, true)
    }

    /// 持ち上げたばかりの、約束の成り立つことが分かっているブロックから始める。
    ///
    /// 持ち上げ (`crate::lift`) は約束の成り立つブロックだけを返すので、実行の統括は検査を一度も繰り返さない。
    /// 約束の成り立たないブロックへ使ってはいけない (元のまま返すとは限らない)。
    ///
    /// # 契約
    /// - 前: ブロックは整っている (well_formed) @caller
    /// - 後: new と同じ @test(recycled_nodes_do_not_change_lift_or_simplify)
    #[must_use]
    pub fn new_wellformed(block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>) -> Self {
        debug_assert!(block.well_formed());
        Self::start(block, recycle, false)
    }

    /// 必要なら約束を確かめて、初めの簡約まで進める。
    fn start(mut block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>, check: bool) -> Self {
        if check && !block.well_formed() {
            return Self { block, folded: None, live: Vec::new(), loaded: Vec::new(), removal: None };
        }
        let Some(folded) = fold(&block) else { return Self { block, folded: None, live: Vec::new(), loaded: Vec::new(), removal: None } };
        let mut live = alloc::vec![false; folded.table.nodes.len()];
        remap_refs(&mut block, |value| mapped_root(&folded.map, &mut live, value));
        let mut old = core::mem::take(&mut block.nodes);
        if let Some(recycle) = recycle
            && old.capacity() <= 4096
        {
            old.clear();
            *recycle = old;
        } else {
            drop(old);
        }

        // 読み出しの作用から、fold の表の値を一度だけ索引にする。
        let mut loaded = alloc::vec![None; block.effects.len()];
        for (at, node) in folded.table.nodes.iter().enumerate() {
            if let Node::Load(k) = *node
                && let Some(slot) = loaded.get_mut(k.index())
                && slot.is_none()
            {
                *slot = Value::at(at);
            }
        }
        Self { block, folded: Some(folded), live, loaded, removal: None }
    }

    /// 重複ロードを除けるかだけを調べる (値や作用はまだ書き換えない)。
    ///
    /// # 契約
    /// - 後: 除く読み出しがあれば真 @test(deduplicated_loads_match_the_reference)
    #[must_use]
    pub fn dedupe(mut self) -> (Self, bool) {
        if self.folded.is_none() {
            return (self, false);
        }
        let load_node = |k: usize| self.loaded.get(k).copied().flatten();
        if let Some(removal) = removal(&self.block, load_node) {
            self.removal = Some(removal);
            return (self, true);
        }
        (self, false)
    }

    /// 残りの書き換えと掃除をして返す。除く読み出しがあれば、その値を前の読み出しへ直接付け替える。
    ///
    /// # 契約
    /// - 後: 簡約して重複ロードを除いたブロック @test(simplify_and_dedupe_are_equivalent_on_sse_blocks)
    #[must_use]
    pub fn finish(mut self) -> Block<M> {
        let Some(mut folded) = self.folded.take() else { return self.block };
        let mut rewritten = false;
        if let Some(removal) = self.removal {
            let load_node = |k: usize| self.loaded.get(k).copied().flatten();
            if let Some((effects, steps)) = incorporate(&mut folded.table, &self.block.effects, &self.block.steps, &removal, load_node) {
                self.block.effects = effects;
                self.block.steps = steps;
                rewritten = true;
            }
        }
        if rewritten {
            // 読み出しを付け替えた後の根だけを見直す。除かなかったブロックでは、写したときに刻んだ生きた値を使う。
            self.live = live_roots_after(&self.block, folded.table.nodes.len());
        }
        finish(self.block, folded, self.live)
    }
}

/// 所有するブロックを簡約し、重複ロードを除く。二度目の簡約で共有の表を作り直さず、読み出しを除いたかを返す。
///
/// 結果は [`crate::simplify::simplify_owned`] の後で [`crate::dedupe::dedupe_loads_changed`] を適用し、変わったときだけ
/// もう一度簡約したものと同じ意味だが、節の番号は違ってよい。約束の成り立たないブロックはそのまま `false` を返す。
///
/// # 契約
/// - 後: 簡約して重複ロードを除いたブロックと、読み出しを除いたか。作用と statepoint は外から見える振る舞いを保つ @test(simplify_and_dedupe_are_equivalent_on_sse_blocks) @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub fn simplify_dedupe_owned_recycling<M: Isa>(block: Block<M>, recycle: Option<&mut Vec<NodeOf<M>>>) -> (Block<M>, bool) {
    let effects = block.effects.len();
    let (pass, _) = SimplifyDedupe::new(block, recycle).dedupe();
    let finished = pass.finish();
    let deduped = finished.effects.len() < effects;
    (finished, deduped)
}
