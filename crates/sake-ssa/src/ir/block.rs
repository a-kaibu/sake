//! ブロックと、その組み立てと照らし。

use super::Lanes as _;
use alloc::vec::Vec;
use sake_num::{Absent, OrAbsent as _};
use crate::isa::{Action, Entry, FlagRecipe, Isa, LazyFlags, Statepoint, X86};
use super::{EffectId, Kind, Lazy, LazyKind, Node, Step, Stop, Value, position};

/// 一つのブロック。`M` は CPU の種類 (既定は 32 ビットの x86)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block<M: Isa = X86> {
    /// 最初の命令のアドレス。
    pub start: M::Word,
    /// 最後の命令の次のアドレス (命令は `start` から `end` の手前までを続けて占める)。
    pub end: M::Word,
    /// 値。
    pub nodes: Vec<NodeOf<M>>,
    /// メモリの作用 (命令の順)。
    pub effects: Vec<M::Effect>,
    /// 命令。
    pub steps: Vec<Step<M>>,
    /// 終わった理由。
    pub stop: Stop,
}

/// CPU の種類 `M` のブロックの値。
pub type NodeOf<M> = Node<<M as Isa>::Word, <M as Isa>::Input, <M as Isa>::Lanes>;

impl<M: Isa> Block<M> {
    /// 値の定義。
    ///
    /// # 契約
    /// - 拒む: 値の番号が表の外なら `None`
    /// - 後: 値 `value` の定義 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn node(&self, value: Value) -> Option<NodeOf<M>> {
        self.node_at(value.index())
    }

    /// 値 `value` が定数なら、その数。
    ///
    /// # 契約
    /// - 拒む: 値が定数でないか、番号が表の外なら `None`
    /// - 後: 定数の数 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub fn constant(&self, value: Value) -> Option<M::Word> {
        self.node(value)?.constant()
    }

    /// 値の表の `at` 番目の定義。CPU の種類を決めた所では、欄 `nodes`・`effects`・`start` の代わりにこれと
    /// [`Block::effect`]・[`Block::start`] を通す (docs/flux.md)。
    ///
    /// # 契約
    /// - 拒む: `at` が表の外なら `None`
    /// - 後: `at` 番目の値の定義 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn node_at(&self, at: usize) -> Option<NodeOf<M>> {
        self.nodes.get(at).copied()
    }

    /// 作用の表の `at` 番目の作用。
    ///
    /// # 契約
    /// - 拒む: `at` が表の外なら `None`
    /// - 後: `at` 番目の作用 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn effect(&self, at: usize) -> Option<M::Effect> {
        self.effects.get(at).copied()
    }

    /// 最初の命令の番地。
    ///
    /// # 契約
    /// - 後: 欄 `start` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn start(&self) -> M::Word {
        self.start
    }

    /// 最後の命令の次の番地。
    ///
    /// # 契約
    /// - 後: 欄 `end` の値 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub const fn end(&self) -> M::Word {
        self.end
    }

    /// 命令 `step` の作用。
    ///
    /// # 契約
    /// - 拒む: 範囲が作用の列の外なら `None`
    /// - 後: 命令 `step` の作用の範囲 @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn effects_of(&self, step: &Step<M>) -> Option<&[M::Effect]> {
        self.effects.get(position(step.first)..position(step.end))
    }

    /// 作用と statepoint が使う値 (ブロックの外から見える値)。
    ///
    /// # 契約
    /// - 後: 作用の番地と書く値、各 statepoint の値と遅延したフラグの値 (ブロックの外から見える値) を、作用の順、次に命令の順で @test(simplify_is_equivalent_on_random_blocks)
    pub fn roots(&self) -> impl Iterator<Item = Value> + '_ {
        let effects = self.effects.iter().flat_map(|effect| effect.operands());
        let states = self.steps.iter().flat_map(|step| step.after.values().chain(step.lazy.into_iter().flat_map(Lazy::values)));
        effects.chain(states)
    }

    /// 各値が決まる時: 0 はブロックの入口、k + 1 は作用 k の後 (読み出しの値は、その作用の後で
    /// 決まる)。値の番号の約束が成り立たなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 値が前の値でない値を使うか、読み出しの値の作用が読み出しでないか、同じ作用の値が二つあれば `None`
    /// - 後: 各値が決まる時 (0 は入口、k + 1 は作用 k の後) @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn times(&self) -> Option<Vec<u32>> {
        let mut times: Vec<u32> = Vec::with_capacity(self.nodes.len());
        let mut loaded = alloc::vec![false; self.effects.len()];
        for (at, node) in self.nodes.iter().enumerate() {
            let before = |value: Value| (value.index() < at).then(|| times.get(value.index()).copied()).flatten();
            let time = match *node {
                Node::Const(_) | Node::Input(_) => 0,
                Node::Load(effect) => {
                    let k = effect.index();
                    let once = loaded.get_mut(k)?;
                    if *once || !self.effects.get(k).is_some_and(|effect| effect.yields()) {
                        return None;
                    }
                    *once = true;
                    effect.0.checked_add(1)?
                }
                Node::Bin(_, a, b) => before(a)?.max(before(b)?),
                Node::Un(_, a) => before(a)?,
                Node::Select(c, a, b) | Node::Wide(_, c, a, b) => before(c)?.max(before(a)?).max(before(b)?),
                Node::Packed(op) => {
                    let mut time = 0;
                    for value in op.operands().into_iter().flatten() {
                        time = before(value)?.max(time);
                    }
                    time
                }
            };
            times.push(time);
        }
        Some(times)
    }

    /// 値の番号を、決まる時 ([`Block::times`]) の順に並べたもの (同じ時なら番号の順) と、その時。
    /// 値の番号の約束が成り立たなければ `None`。
    ///
    /// # 契約
    /// - 拒む: times と同じ
    /// - 後: 値の番号を決まる時の順 (同じ時なら番号の順) に並べたものと、その時 @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn schedule(&self) -> Option<(Vec<usize>, Vec<u32>)> {
        let times = self.times()?;
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|at| times.get(*at).copied().absent(Absent::PastEnd, u32::MAX));
        Some((order, times))
    }

    /// 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は作用 k より前に決まる値
    /// だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 ([`Effect::commits`]) の後は
    /// XMM の欄の書き込みだけで (書いた後に命令が止まらない)、メモリへの書き込みは範囲の最後に一つまでで、
    /// x87 の命令と MMX の命令は混ざらず ([`Unit`])、statepoint はその命令までに決まる値だけを使う。
    ///
    /// # 契約
    /// - 後: 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は時 k までに決まる値だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 (Effect::commits) の後は XMM の欄の書き込みだけで、メモリへの書き込みは範囲の最後に一つまでで、x87 の命令と MMX の命令は混ざらず、statepoint はその命令の範囲の終わりまでに決まる値だけを使う @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn well_formed(&self) -> bool {
        self.checked_times().is_some()
    }

    /// 値の番号と作用・各 statepoint を検査し、その検査に使った時の表を返す。
    /// 呼び出し側から表を受け取らないので、別のブロックの検査結果は使えない。
    ///
    /// # 契約
    /// - 拒む: well_formed でないブロックは None
    /// - 後: well_formed なブロックについてのみ times と同じ表を返す @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn checked_times(&self) -> Option<Vec<u32>> {
        self.times().filter(|times| self.effects_and_states_ok(times))
    }

    /// 値の種類 (値の番号の順)。
    ///
    /// # 契約
    /// - 後: 値ごとに、一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    #[must_use]
    pub fn kinds(&self) -> Vec<Kind> {
        self.nodes
            .iter()
            .map(|node| match *node {
                Node::Input(input) => input.kind(),
                Node::Load(k) => self.effects.get(k.index()).map(|effect| effect.kind()).absent(Absent::PastEnd, Kind::Word),
                Node::Packed(op) => op.kind(),
                Node::Const(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => Kind::Word,
            })
            .collect()
    }

    /// 値を使う所が、どこも値の種類 (一語か 128 ビットか) と合うか。
    ///
    /// # 契約
    /// - 後: 値・作用・statepoint・遅延したフラグの使う値の種類が、どれも使う所の種類と等しければ真 @test(blocks_that_confuse_words_and_vectors_are_refused)
    pub(super) fn kinds_ok(&self) -> bool {
        if !M::Lanes::ANY {
            return true;
        }
        let kinds = self.kinds();
        let is = |value: Value, kind: Kind| kinds.get(value.index()) == Some(&kind);
        let nodes = self.nodes.iter().all(|node| match *node {
            Node::Const(_) | Node::Input(_) | Node::Load(_) => true,
            Node::Bin(_, a, b) => is(a, Kind::Word) && is(b, Kind::Word),
            Node::Un(_, a) => is(a, Kind::Word),
            Node::Select(c, a, b) | Node::Wide(_, c, a, b) => is(c, Kind::Word) && is(a, Kind::Word) && is(b, Kind::Word),
            Node::Packed(op) => op.operands().into_iter().flatten().enumerate().all(|(at, value)| is(value, op.operand(at))),
        });
        let effects = self.effects.iter().all(|effect| effect.operands().enumerate().all(|(at, value)| is(value, effect.operand(at))));
        let steps = self.steps.iter().all(|step| step.after.values().enumerate().all(|(at, value)| is(value, M::State::operand(at))) && step.lazy.into_iter().flat_map(Lazy::values).all(|value| is(value, Kind::Word)));
        nodes && effects && steps
    }

    /// 作用の範囲・順と statepoint の値を確かめる。
    pub(super) fn effects_and_states_ok(&self, times: &[u32]) -> bool {
        let time = |value: Value| times.get(value.index()).copied();
        // 番号が 32 ビットに収まらない作用は、値からも欄の読み出しからも指せないので約束を守らない。
        let effects_ok = self.effects.iter().enumerate().all(|(k, effect)| EffectId::at(k).is_some_and(|k| effect.operands().all(|value| time(value).is_some_and(|t| t <= k.0))));
        let mut expected = 0u32;
        for step in &self.steps {
            if step.first != expected || step.end < step.first {
                return false;
            }
            if self.effects_of(step).is_none() {
                return false;
            }
            if !step.after.values().chain(step.lazy.into_iter().flat_map(Lazy::values)).all(|value| time(value).is_some_and(|t| t <= step.end)) {
                return false;
            }
            // 定数の非零シフトだけが遅延できる (全ての状態フラグを決めることを需要が仮定する)。
            if let Some(lazy) = step.lazy
                && let FlagRecipe::X86(LazyKind::Shl | LazyKind::Shr | LazyKind::Sar, bits) = lazy.op.recipe()
            {
                let max = M::Word::from(if bits == 64 { 63 } else { 31 });
                if !self.constant(lazy.b).is_some_and(|count| count > M::Word::from(0) && count <= max) {
                    return false;
                }
            }
            expected = step.end;
        }
        self.kinds_ok() && effects_ok && usize::try_from(expected).ok() == Some(self.effects.len()) && M::Effect::ordered(&self.effects, self.steps.iter().filter_map(|step| self.effects_of(step)))
    }
}
