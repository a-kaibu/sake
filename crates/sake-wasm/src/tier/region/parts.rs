//! 領域の中の一つの部分の終わりと、次への持ち越し。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Lazy, LazyKind, LazyOp, Step, Value};
use wasm_encoder::Instruction;
use crate::tier::entry::holds_entry;
use crate::tier::{ENTRY, ENTRY_FLAGS, REG_SLOTS, Tier};
use crate::plan::count_steps;
use crate::ways::{self, Branches, Way};
use super::{Finish, Shared};

/// ブロックの境で EFLAGS を持つ形。
#[derive(Clone, Copy)]
pub(super) enum Carried {
    /// 遅延した形で書く命令は、形のまま持つ。
    Form,
    /// 値そのものを持つ。次のブロックが読むのは `live` のビット。
    Value { live: u32 },
}

/// 局所変数に積む一つの値。
enum Push {
    Value(Value),
    Full(Lazy<LazyOp>),
    Carry(Lazy<LazyOp>),
}

impl Tier<'_> {
    /// ブロックの終わり: 後の状態を局所変数へ移し、次のブロックへ移る。
    ///
    /// # 契約
    /// - 後: XMM・x87・MMX を記憶へ、レジスタと EFLAGS を局所変数へ書き、`count` を数え、行き先が領域の中ならそのブロックへ、外なら出口へ移る命令を足す @test(joined_programs_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Shared, &[Block], usize, Finish) -> ())]
    pub(super) fn part_end(&mut self, shared: Shared, blocks: &[Block], index: usize, finish: Finish) {
        let Finish { way, count, carried, guarded, order } = finish;
        let block = self.block;
        let Some(last) = block.steps.last().copied() else { return };
        self.flush_halves();
        self.x87_flush(Some(last));
        self.mmx_flush(Some(last));
        let branches = Branches::of(blocks, index, way, order);
        let inverted = match way.chooser() {
            Some(value) if matches!(way, Way::Fork(..)) && branches.inverts() => self.inverted_condition(value),
            Some(value) => {
                self.value(value);
                false
            }
            None => false,
        };
        self.carry(shared, last, carried);
        count_steps(self, count);
        ways::go(self, way, branches, ways::Exit { next: shared.next, status: self.status, inverted, resume: shared.resume.filter(|_| guarded) });
    }

    /// 命令 `step` の後のレジスタと EFLAGS を、ブロックの境の局所変数へ移す。[`Carried::Value`] なら EFLAGS は値
    /// そのものにする。ただし次が CF だけを読み、CF を安く作れる演算なら、形のまま持って入口の EFLAGS の CF だけを
    /// 作る (毎周 `env.flags` を呼ばない)。
    ///
    /// # 契約
    /// - 前: 状態を書くのに要る値は計算してある @caller
    /// - 後: 変わるレジスタの入口の局所変数と、EFLAGS を書く命令なら ENTRY_FLAGS と遅延したフラグの局所変数を、命令の後の値にする命令を足す (全て読んでから書く) @test(joined_programs_match_the_reference)
    pub(super) fn carry(&mut self, shared: Shared, step: Step, carried: Carried) {
        let block = self.block;
        let state = step.after();
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs) {
            if !holds_entry(block, index, value) {
                self.value(value);
            }
        }
        let (flags, op) = match flags_write(block, &step) {
            FlagsWrite::Unchanged => ([const { None }; 3], None),
            FlagsWrite::Lazy(lazy) => match carried {
                Carried::Value { live } if !carries_alone(lazy.op, live) => ([Some((Push::Full(lazy), ENTRY_FLAGS)), None, None], Some(0)),
                Carried::Value { .. } => ([Some((Push::Value(lazy.a), shared.lazy_a)), Some((Push::Value(lazy.b), shared.lazy_b)), Some((Push::Carry(lazy), ENTRY_FLAGS))], Some(lazy.op.code())),
                Carried::Form => (
                    [Some((Push::Value(lazy.a), shared.lazy_a)), Some((Push::Value(lazy.b), shared.lazy_b)), writes_prior(block, lazy).then_some((Push::Value(lazy.prior), ENTRY_FLAGS))],
                    Some(lazy.op.code()),
                ),
            },
            FlagsWrite::Value(value) => ([Some((Push::Value(value), ENTRY_FLAGS)), None, None], Some(0)),
        };
        for (push, _) in flags.iter().flatten() {
            match *push {
                Push::Value(value) => self.value(value),
                Push::Full(lazy) => self.reconstruct(lazy),
                Push::Carry(lazy) => self.with_carry(lazy),
            }
        }
        for (_, target) in flags.iter().rev().flatten() {
            let target = *target;
            self.op(Instruction::LocalSet(target));
        }
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs).rev() {
            if !holds_entry(block, index, value) {
                self.op(Instruction::LocalSet(ENTRY.saturating_add(index)));
            }
        }
        if let Some(op) = op {
            self.konst(op);
            self.op(Instruction::LocalSet(shared.lazy_op));
        }
    }
}

/// 次が `live` のビットだけを読むとき、演算 `op` の形を持ったまま CF だけを作れるか: CF のほかを読まず、演算が
/// 全ての状態フラグを決め (出口が形を書いても前のフラグに頼らない)、CF が引数から一つの比較で出る。
const fn carries_alone(op: LazyOp, live: u32) -> bool {
    live & !sake_cpu::Flags::CF == 0 && !op.keeps_carry && matches!(op.kind, LazyKind::Sub | LazyKind::Logic)
}
