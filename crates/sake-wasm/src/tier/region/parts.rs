//! 領域の中の一つの部分の終わりと、次への持ち越し。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Step};
use wasm_encoder::Instruction;
use crate::tier::entry::holds_entry;
use crate::tier::{ENTRY, ENTRY_FLAGS, REG_SLOTS, Tier};
use crate::plan::count_steps;
use crate::ways::{self, Branches, Way};
use super::{Finish, Shared};

impl Tier<'_> {
    /// ブロックの終わり: 後の状態を局所変数へ移し、次のブロックへ移る。
    ///
    /// # 契約
    /// - 後: XMM・x87・MMX を記憶へ、レジスタと EFLAGS を局所変数へ書き、`count` を数え、行き先が領域の中ならそのブロックへ、外なら出口へ移る命令を足す @test(joined_programs_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Shared, &[Block], usize, Finish) -> ())]
    pub(super) fn part_end(&mut self, shared: Shared, blocks: &[Block], index: usize, finish: Finish) {
        let Finish { way, count, full, guarded, order } = finish;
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
        self.carry(shared, last, full);
        count_steps(self, count);
        ways::go(self, way, branches, ways::Exit { next: shared.next, status: self.status, inverted, resume: shared.resume.filter(|_| guarded) });
    }

    /// 命令 `step` の後のレジスタと EFLAGS を、ブロックの境の局所変数へ移す。`full` なら EFLAGS は値そのものにする。
    ///
    /// # 契約
    /// - 前: 状態を書くのに要る値は計算してある @caller
    /// - 後: 変わるレジスタの入口の局所変数と、EFLAGS を書く命令なら ENTRY_FLAGS と遅延したフラグの局所変数を、命令の後の値にする命令を足す (全て読んでから書く) @test(joined_programs_match_the_reference)
    pub(super) fn carry(&mut self, shared: Shared, step: Step, full: bool) {
        let block = self.block;
        let state = step.after();
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。
        for ((index, _), value) in REG_SLOTS.into_iter().zip(state.regs) {
            if !holds_entry(block, index, value) {
                self.value(value);
            }
        }
        let (flags, op) = match flags_write(block, &step) {
            FlagsWrite::Unchanged => ([None; 3], None),
            FlagsWrite::Lazy(lazy) if !full => (
                [Some((lazy.a, shared.lazy_a)), Some((lazy.b, shared.lazy_b)), writes_prior(block, lazy).then_some((lazy.prior, ENTRY_FLAGS))],
                Some(lazy.op.code()),
            ),
            FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => ([Some((state.flags, ENTRY_FLAGS)), None, None], Some(0)),
        };
        // full で遅延した形のとき、欄の値は形を env.flags で作ったもの (値は積む順だけ合わせる)。
        let rematerialize = match flags_write(block, &step) {
            FlagsWrite::Lazy(lazy) if full => Some(lazy),
            FlagsWrite::Unchanged | FlagsWrite::Lazy(_) | FlagsWrite::Value(_) => None,
        };
        for (at, (value, _)) in flags.into_iter().flatten().enumerate() {
            match rematerialize.filter(|_| at == 0) {
                Some(lazy) => self.reconstruct(lazy),
                None => self.value(value),
            }
        }
        for (_, target) in flags.into_iter().rev().flatten() {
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
