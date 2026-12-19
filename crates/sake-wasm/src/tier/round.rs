//! 最適化の段の周: 最後の statepoint の EIP がブロックの先頭なら、周の入口の局所変数を写して先頭へ戻る。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::Step;
use wasm_encoder::Instruction;

use super::{DONE, ENTRY, Tier, local};

impl Tier<'_> {
    /// 次の周へ: 最後の statepoint の EIP がブロックの先頭で、実行量が残っていれば、周の入口を最後の
    /// statepoint にして先頭へ戻る (`state` の値は本筋で計算してある)。
    ///
    /// # 契約
    /// - 前: `state` の値は本筋で計算してある @caller
    /// - 後: 最後の statepoint の EIP がブロックの先頭で実行量が残っていれば、周の入口を最後の statepoint にして先頭へ戻る命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Step, u32) -> ())]
    pub(super) fn again(&mut self, step: Step, count: u32) {
        let state = step.after;
        self.op(Instruction::LocalGet(local(self.block, state.eip)));
        self.konst(self.block.start);
        self.op(Instruction::I32Eq);
        self.op(Instruction::LocalGet(0));
        self.op(Instruction::LocalGet(DONE));
        self.op(Instruction::I64Const(i64::from(count)));
        self.op(Instruction::I64Add);
        self.op(Instruction::I64GtU);
        self.op(Instruction::I32And);
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        // 値は別の欄の入口の局所変数のこともある (XCHG など) ので、全て積んでから逆の順に写す。記憶の EFLAGS
        // は書かない (周の入口で抜けるときに store_loop_flags が局所変数から書く)。
        let mut moved = Vec::new();
        for (index, value) in (0u32..).zip(state.regs) {
            if !self.kept(index) {
                self.op(Instruction::LocalGet(local(self.block, value)));
                moved.push(index);
            }
        }
        // 入口の EFLAGS の局所変数は、本筋が読むビットが正しい値にする: 値そのものか、遅延した形の前の
        // EFLAGS (演算が決めるビットを本筋が入口から読まないとき)。
        let block = self.block;
        let loop_full = self.loop_full;
        let next_flags = match flags_write(block, &step) {
            FlagsWrite::Unchanged => None,
            FlagsWrite::Lazy(lazy) => match loop_full {
                true => Some(state.flags),
                false => writes_prior(block, lazy).then_some(lazy.prior),
            },
            FlagsWrite::Value(value) => Some(value),
        };
        let mut loads: Vec<u32> = Vec::new();
        let mut targets: Vec<u32> = moved.iter().map(|index| ENTRY.saturating_add(*index)).collect();
        if let Some(value) = next_flags {
            loads.push(local(block, value));
            targets.push(ENTRY.saturating_add(8));
        }
        let loop_flags = self.loop_flags;
        let (loop_a, loop_b) = (self.loop_a, self.loop_b);
        if let FlagsWrite::Lazy(lazy) = loop_flags
            && !loop_full
        {
            for (value, target) in [(lazy.a, loop_a), (lazy.b, loop_b)] {
                loads.push(local(block, value));
                targets.push(target);
            }
        }
        for at in loads {
            self.op(Instruction::LocalGet(at));
        }
        for target in targets.iter().rev() {
            self.op(Instruction::LocalSet(*target));
        }
        self.op(Instruction::LocalGet(DONE));
        self.op(Instruction::I64Const(i64::from(count)));
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalSet(DONE));
        // If の中から外の loop へ。
        self.op(Instruction::Br(1));
        self.op(Instruction::End);
    }

}
