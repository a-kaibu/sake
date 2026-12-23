//! 最適化の段の周: 最後の statepoint の EIP がブロックの先頭なら、周の入口の局所変数を写して先頭へ戻る。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::Step;
use wasm_encoder::Instruction;

use super::{ENTRY, Tier, local};

impl Tier<'_> {
    /// 次の周へ: 最後の statepoint の EIP がブロックの先頭で、実行量が残っていれば、周の入口を最後の
    /// statepoint にして先頭へ戻る (`state` の値は本筋で計算してある)。
    #[flux_rs::spec(fn(&mut Self, Step, u32) -> ())]
    pub(super) fn again(&mut self, step: Step, count: u32) {
        let state = step.after();
        self.op(Instruction::LocalGet(local(self.block, state.eip)));
        self.konst(self.block.start());
        self.op(Instruction::I32Eq);
        crate::plan::if_repeating(self, count);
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
        crate::plan::next_round(self, count);
    }

}
