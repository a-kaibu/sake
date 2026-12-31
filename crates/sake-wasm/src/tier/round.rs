//! 最適化の段の周: 最後の statepoint の EIP がブロックの先頭なら、周の入口の局所変数を写して先頭へ戻る。

use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::{Block, Node, Step, Value};
use wasm_encoder::{BlockType, Instruction};

use super::{DONE, ENTRY, Tier, local};

/// 行き先を組み立てなくても、繰り返すかを決められる直接分岐。
pub(super) fn direct(block: &Block, eip: Value) -> bool {
    if let Some(Node::Select(_, a, b)) = block.node(eip) {
        matches!((block.node(a), block.node(b)), (Some(Node::Const(x)), Some(Node::Const(y))) if x != y)
    } else {
        matches!(block.node(eip), Some(Node::Const(_)))
    }
}

impl Tier<'_> {
    /// 条件分岐なら、反復するときだけ入る if を開く。無条件の直接分岐なら開かない。
    #[flux_rs::spec(fn(&mut Self, Value) -> bool)]
    fn if_returning(&mut self, eip: Value) -> bool {
        let Some(Node::Select(c, a, b)) = self.block.node(eip) else { return false };
        let (test, yes, _) = self.selected(c, a, b);
        self.value(test);
        // 条件の式が残れば計算した値を保存し、出口の select は同じ値を使う。
        let save = if let Some(slot) = self.inline.get_mut(test.index()) { core::mem::take(slot) } else { false };
        if save {
            self.op(Instruction::LocalTee(local(self.block, test)));
        }
        if self.block.node(yes) != Some(Node::Const(self.block.start())) {
            self.op(Instruction::I32Eqz);
        }
        self.op(Instruction::If(BlockType::Empty));
        true
    }

    /// 周を終えてから、次の周へ移るかを決める。
    ///
    /// # 契約
    /// - 前: 周の入口で残りの実行量が `count` 以上だと確かめ、本筋の値を全て計算した @caller
    /// - 後: DONE に一周分を一度だけ足す。先頭へ戻るとき、出口を共用するなら一周分、他は一命令分の実行量が残っていれば次の周へ移る @test(a_completed_round_is_counted_once) @test(the_last_round_counts_toward_the_budget_before_chaining) @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call)
    #[flux_rs::spec(fn(&mut Self, Step, u32) -> ())]
    pub(super) fn again(&mut self, step: Step, count: u32) {
        let eip = step.after().eip;
        crate::plan::count_steps(self, count);
        if let Some(partial) = self.partial {
            let conditional = self.if_returning(eip);
            // 一周分に足りるかをここで確かめ、すぐ次の周の本体へ戻る。
            self.op(Instruction::LocalGet(0));
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Sub);
            self.op(Instruction::I64Const(i64::from(count)));
            self.op(Instruction::I64GeU);
            self.op(Instruction::If(BlockType::Empty));
            self.carry_round(step);
            self.op(Instruction::Br(if conditional { 2 } else { 1 }));
            self.op(Instruction::End);
            // この道だけが partial (初期値 0) を書く。この後は繰り返さず、残り 0 なら連結する。
            self.op(Instruction::LocalGet(0));
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Ne);
            self.op(Instruction::LocalSet(partial));
            if conditional {
                self.op(Instruction::End);
            }
        } else {
            // 間接分岐などでは、行き先を比べて実行量が残っていれば次の周の入口で一周分を確かめる。
            self.op(Instruction::LocalGet(local(self.block, eip)));
            self.konst(self.block.start());
            self.op(Instruction::I32Eq);
            self.op(Instruction::If(BlockType::Empty));
            self.op(Instruction::LocalGet(0));
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eq);
            self.op(Instruction::BrIf(0));
            self.carry_round(step);
            self.op(Instruction::Br(1));
            self.op(Instruction::End);
        }
    }

    /// 周の終わりの値を次の周の入口へ写す。
    fn carry_round(&mut self, step: Step) {
        let state = step.after();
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
        // 周の途中で抜けるか、次の周の入口で実行量を確かめるときだけ、遅延フラグの引数を持ち回る。
        let carry_lazy = self.partial.is_none() || !block.effects.is_empty();
        let loop_flags = match self.loop_flags {
            FlagsWrite::Lazy(lazy) if !loop_full && carry_lazy => Some(lazy),
            FlagsWrite::Lazy(_) | FlagsWrite::Unchanged | FlagsWrite::Value(_) => None,
        };
        let (loop_a, loop_b) = (self.loop_a, self.loop_b);
        let flags = [next_flags.map(|value| (value, ENTRY.saturating_add(8))),
            loop_flags.map(|lazy| (lazy.a, loop_a)), loop_flags.map(|lazy| (lazy.b, loop_b))];
        // full の周で遅延した形のとき、入口の EFLAGS の局所変数に置く値は形を env.flags で作ったもの (積む順だけ合わせる)。
        let rematerialize = match flags_write(block, &step) {
            FlagsWrite::Lazy(lazy) if loop_full => Some(lazy),
            FlagsWrite::Lazy(_) | FlagsWrite::Unchanged | FlagsWrite::Value(_) => None,
        };
        for (at, (value, _)) in flags.into_iter().flatten().enumerate() {
            match rematerialize.filter(|_| at == 0) {
                Some(lazy) => self.reconstruct(lazy),
                None => self.op(Instruction::LocalGet(local(block, value))),
            }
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
    }
}
