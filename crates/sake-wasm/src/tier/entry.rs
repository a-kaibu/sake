//! 最適化の段の入口: 入口で状態の記憶から読むレジスタを決める。

use sake_cpu::Reg;
use sake_ssa::demand::{FlagsWrite, flags_write};
use sake_ssa::ir::{Block, Input, Node, Step, Value};

use super::operands;

/// 値 `value` がレジスタの欄 `index` の入口の値そのものか。
///
/// # 契約
/// - 後: 値 `value` がレジスタの欄 `index` の入口の値そのものか
///
/// 篩型で絞らない: 番号はどの値でも (調べるだけ)
#[flux_rs::spec(fn(&Block, u32, Value) -> bool)]
pub(super) fn holds_entry(block: &Block, index: u32, value: Value) -> bool {
    Reg::ALL.into_iter().find(|reg| reg.number() == index).is_some_and(|reg| block.nodes.get(value.index()) == Some(&Node::Input(Input::Reg(reg))))
}

/// 命令 `step` の後の値が入口の値そのものであるレジスタの欄 (番号の順)。
///
/// # 契約
/// - 後: 欄ごとに、命令 `step` の後の値が入口の値そのものか
#[flux_rs::spec(fn(&Block, &Step) -> [bool; 8])]
fn unchanged(block: &Block, step: &Step) -> [bool; 8] {
    let mut same = [true; 8];
    for ((index, value), slot) in (0u32..).zip(step.after().regs).zip(&mut same) {
        *slot = holds_entry(block, index, value);
    }
    same
}

/// レジスタの欄ごとに (番号の順)、最後の statepoint が入口の値のまま残すか。
///
/// # 契約
/// - 後: 欄ごとに、最後の statepoint の値が入口の値そのものか (命令が無ければ全て真) @test(registers_the_loop_keeps_are_not_written_back)
#[flux_rs::spec(fn(&Block) -> [bool; 8])]
pub(super) fn kept(block: &Block) -> [bool; 8] {
    block.steps.last().map_or([true; 8], |last| unchanged(block, last))
}

/// 領域のどのブロックのどの命令の後も入口の値のまま残る、レジスタ (番号の順) と EFLAGS。領域のただ一つの出口は、どの命令の後の状態で
/// 出てきたかを知らずに書くので、最後の statepoint だけで決めた表 ([`kept`]) では足りない。作るのは [`Untouched::across`] だけ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Untouched {
    regs: [bool; 8],
    flags: bool,
}

impl Untouched {
    /// # 契約
    /// - 後: 欄ごとに、`blocks` の全ての statepoint の値が入口の値そのものか。EFLAGS も同じ (書き方が Unchanged) @test(a_fault_between_two_swaps_leaves_the_swapped_registers) @test(registers_restored_by_their_block_are_right_at_every_fault) @test(a_fault_between_two_carry_flips_leaves_the_flipped_flags)
    #[flux_rs::spec(fn(&[Block]) -> Untouched)]
    pub(super) fn across(blocks: &[Block]) -> Untouched {
        blocks.iter().fold(Untouched { regs: [true; 8], flags: true }, Untouched::and)
    }

    /// # 契約
    /// - 後: self の真の欄のうち、`block` のどの命令の後も入口の値そのものである欄だけを真にした表
    #[flux_rs::spec(fn(Self, &Block) -> Untouched)]
    fn and(self, block: &Block) -> Untouched {
        let Untouched { mut regs, mut flags } = self;
        for step in &block.steps {
            for (slot, same) in regs.iter_mut().zip(unchanged(block, step)) {
                *slot = *slot && same;
            }
            flags = flags && flags_write(block, step) == FlagsWrite::Unchanged;
        }
        Untouched { regs, flags }
    }

    /// # 契約
    /// - 後: レジスタの欄ごとの真偽 (番号の順)
    #[flux_rs::spec(fn(Self) -> [bool; 8])]
    pub(super) const fn regs(self) -> [bool; 8] {
        self.regs
    }

    /// # 契約
    /// - 後: EFLAGS がどの命令の後も入口の値のまま残るか
    pub(super) const fn flags(self) -> bool {
        self.flags
    }
}

/// 入口で記憶から読むレジスタ: 入口の値を値の式・作用・EIP・EFLAGS (遅延した形の引数を含む) が使うか、
/// statepoint の欄へ書く (入口の値のまま残る欄の入口の値は書かない) か、入口の値のまま残らない欄
/// (周の入口で抜けるときと次の周へ移るときに局所変数を使う)。他の欄は読まない (局所変数を使わない)。
///
/// # 契約
/// - 後: 欄ごとに、入口の値を使う命令を作りうるか: 値・作用・EIP・EFLAGS・遅延した形が使う、kept でない欄、kept でも別の欄か入口と違う値として書く @test(only_the_registers_a_block_uses_are_read_at_entry)
///
/// 篩型で絞らない: 整数を受け取らず返さない (読む欄の表を返すだけ)
#[flux_rs::spec(fn(&Block, [bool; 8]) -> [bool; 8])]
pub(super) fn entry_reads(block: &Block, kept: [bool; 8]) -> [bool; 8] {
    let mut read = [false; 8];
    let mut mark = |value: Value| {
        if let Some(Node::Input(Input::Reg(reg))) = block.node(value)
            && let Some(slot) = usize::try_from(reg.number()).ok().and_then(|at| read.get_mut(at))
        {
            *slot = true;
        }
    };
    for node in &block.nodes {
        operands(*node).into_iter().flatten().for_each(&mut mark);
    }
    block.effects.iter().flat_map(|effect| effect.operands()).for_each(&mut mark);
    for step in &block.steps {
        mark(step.after().eip);
        mark(step.after().flags);
        step.lazy().iter().flat_map(|lazy| lazy.values()).for_each(&mut mark);
        for ((index, value), kept) in (0u32..).zip(step.after().regs).zip(kept) {
            if !(kept && holds_entry(block, index, value)) {
                mark(value);
            }
        }
    }
    for (slot, kept) in read.iter_mut().zip(kept) {
        *slot = *slot || !kept;
    }
    read
}
