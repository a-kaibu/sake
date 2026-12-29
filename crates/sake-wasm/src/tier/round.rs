//! 最適化の段の周: 最後の statepoint の EIP がブロックの先頭なら、周の入口の局所変数を写して先頭へ戻る。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use super::{DONE, ENTRY, Tier, local};

impl Tier<'_> {
    /// 周を終えてから、次の周へ移るかを決める。
    ///
    /// # 契約
    /// - 前: 周の入口で残りの実行量が `count` 以上だと確かめ、本筋の値を全て計算した @caller
    /// - 後: DONE に一周分を一度だけ足す。次の EIP が先頭で実行量が残っていれば、最後の状態を入口へ写して戻る @test(a_completed_round_is_counted_once) @test(the_last_round_counts_toward_the_budget_before_chaining) @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call)
    #[flux_rs::spec(fn(&mut Self, Step, u32) -> ())]
    pub(super) fn again(&mut self, step: Step, count: u32) {
        let state = step.after();
        crate::plan::count_steps(self, count);
        // ret や間接分岐で別のブロックへ進むときは、残りの実行量を比べずに出口へ。
        self.op(Instruction::LocalGet(local(self.block, state.eip)));
        self.konst(self.block.start());
        self.op(Instruction::I32Eq);
        self.op(Instruction::If(BlockType::Empty));
        // DONE は budget を超えない。使い切れば次の周へ移らず、残り 0 で連結する。
        self.op(Instruction::LocalGet(0));
        self.op(Instruction::LocalGet(DONE));
        self.op(Instruction::I64Eq);
        self.op(Instruction::BrIf(0));
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。記憶の EFLAGS
        // は書かない (周の入口で抜けるときに store_loop_flags が局所変数から書く)。
        for (index, value) in (0u32..).zip(state.regs) {
            if !self.kept(index) {
                self.op(Instruction::LocalGet(local(self.block, value)));
            }
        }
        // 入口の EFLAGS の局所変数は、本筋が読むビットが正しい値にする: 値そのものか、遅延した形の前の
        // EFLAGS (演算が決めるビットを本筋が入口から読まないとき)。
        let block = self.block;
        let loop_full = self.loop_full;
        let next_flags = match flags_write(block, &step) {
            FlagsWrite::Unchanged => None,
            FlagsWrite::Lazy(lazy) => if loop_full { Some(state.flags) } else { writes_prior(block, lazy).then_some(lazy.prior) },
            FlagsWrite::Value(value) => Some(value),
        };
        let loop_flags = match self.loop_flags {
            FlagsWrite::Lazy(lazy) if !loop_full => Some(lazy),
            FlagsWrite::Lazy(_) | FlagsWrite::Unchanged | FlagsWrite::Value(_) => None,
        };
        let (loop_a, loop_b) = (self.loop_a, self.loop_b);
        let flags = [next_flags.map(|value| (value, ENTRY.saturating_add(8))),
            loop_flags.map(|lazy| (lazy.a, loop_a)), loop_flags.map(|lazy| (lazy.b, loop_b))];
        for (value, _) in flags.into_iter().flatten() {
            self.op(Instruction::LocalGet(local(block, value)));
        }
        // The register set is fixed; reverse the original selection directly
        // instead of keeping a heap-allocated list of destination indices.
        for (_, target) in flags.into_iter().rev().flatten() {
            self.op(Instruction::LocalSet(target));
        }
        for index in (0u32..8).rev() {
            if !self.kept(index) {
                self.op(Instruction::LocalSet(ENTRY.saturating_add(index)));
            }
        }
        self.x87_again();
        self.op(Instruction::Br(1));
        self.op(Instruction::End);
    }

}
