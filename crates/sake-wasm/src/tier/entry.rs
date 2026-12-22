//! 最適化の段の入口: 入口で状態の記憶から読むレジスタを決める。

use sake_ssa::ir::{Input, Node, Value};

use super::{REG_SLOTS, Tier, operands};

impl Tier<'_> {
    /// 入口で記憶から読むレジスタ: 入口の値を値の式・作用・EIP・EFLAGS (遅延した形の引数を含む) が使うか、
    /// statepoint の欄へ書く (入口の値のまま残る欄の入口の値は書かない) か、入口の値のまま残らない欄
    /// (周の入口で抜けるときと次の周へ移るときに局所変数を使う)。他の欄は読まない (局所変数を使わない)。
    ///
    /// # 契約
    /// - 前: self.kept は決めてある @caller
    /// - 後: 欄ごとに、入口の値を使う命令を作りうるか: 値・作用・EIP・EFLAGS・遅延した形が使う、kept でない欄、kept でも別の欄か入口と違う値として書く @test(only_the_registers_a_block_uses_are_read_at_entry)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (読む欄の表を返すだけ)
    #[flux_rs::spec(fn(&Self) -> [bool; 8])]
    pub(super) fn entry_reads(&self) -> [bool; 8] {
        let mut read = [false; 8];
        let mut mark = |value: Value| {
            if let Some(Node::Input(Input::Reg(reg))) = self.block.node(value)
                && let Some(slot) = usize::try_from(reg.number()).ok().and_then(|at| read.get_mut(at))
            {
                *slot = true;
            }
        };
        for node in &self.block.nodes {
            operands(*node).into_iter().flatten().for_each(&mut mark);
        }
        self.block.effects.iter().flat_map(|effect| effect.operands()).for_each(&mut mark);
        for step in &self.block.steps {
            mark(step.after().eip);
            mark(step.after().flags);
            step.lazy().iter().flat_map(|lazy| lazy.values()).for_each(&mut mark);
            for ((index, _), value) in REG_SLOTS.into_iter().zip(step.after().regs) {
                if !(self.kept(index) && self.entry_value(index, value)) {
                    mark(value);
                }
            }
        }
        for (index, slot) in (0u32..).zip(read.iter_mut()) {
            *slot = *slot || !self.kept(index);
        }
        read
    }
}
