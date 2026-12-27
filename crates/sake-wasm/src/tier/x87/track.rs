//! ブロックの中で追う x87 の状態と、使う数。

use sake_cpu::inst::x87::Operand;
use sake_ssa::ir::Moves;
use super::{C1, Fill};

/// 相手 `operand` がメモリなら 1、ST(i) なら 0。
pub(super) const fn memory(operand: Operand) -> u32 {
    match operand {
        Operand::St(_) => 0,
        Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => 1,
    }
}

/// 入口で確かめる形と、周の中で書く欄。ビット s が相対の欄 s。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::tier) struct Needs {
    /// 入口で埋まっている欄。
    pub(in crate::tier) full: u8,
    /// 入口で空きの欄。
    pub(in crate::tier) empty: u8,
    /// 入口の値を読む欄 (倍精度で正確に表せることも確かめて局所変数へ読む)。
    pub(in crate::tier) loaded: u8,
    /// 書く欄 (積む先を含む)。
    pub(in crate::tier) written: u8,
}

/// 相対の欄 `slot` のビット。
pub(super) const fn bit(slot: usize) -> u8 {
    1u8 << (slot & 7)
}

/// 周の中の位置の、x87 の状態の分かっていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tier) struct Track {
    /// TOP − 周の入口の TOP (8 を法として)。
    pub(in crate::tier) off: u8,
    /// 相対の欄ごとの埋まり方。
    pub(in crate::tier) fill: [Fill; 8],
    /// 相対の欄ごとに、周の中で書いた値の f64 の局所変数 (`None` なら周の入口の値: 欄の home の局所変数)。
    pub(in crate::tier) value: [Option<u32>; 8],
    /// C1。
    pub(in crate::tier) c1: C1,
    /// FIP (`None` なら周の入口の値: 局所変数 [`Locals::ip`])。
    pub(in crate::tier) ip: Option<u32>,
    /// 前の命令で必ず抜けた (後の命令は作らない)。
    pub(in crate::tier) dead: bool,
}

impl Track {
    /// 周の入口。
    pub(in crate::tier) const START: Track = Track { off: 0, fill: [Fill::Entry; 8], value: [None; 8], c1: C1::Entry, ip: None, dead: false };

    /// ST(`i`) の相対の欄。
    pub(in crate::tier) fn slot(&self, i: u8) -> usize {
        usize::from(self.off.wrapping_add(i) & 7)
    }

    /// 命令のスタックの動き `moves` を施す。入口の形への前提を `needs` に足す (`loops` なら、読まずに書く入口の欄も
    /// 埋まっていることを前提にする: 周の終わりの形を入口と比べられるように)。
    ///
    /// # 契約
    /// - 拒む: 空きの欄を読むか、埋まった欄へ積むなら偽 (スタックの誤り。`self` は途中まで変わる)
    /// - 後: 読む欄・積む先・書く欄・下ろす欄の埋まり方と off を命令の後にし、入口の形への前提を needs に足して真 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    pub(in crate::tier) fn apply(&mut self, moves: Moves, loops: bool, needs: &mut Needs) -> bool {
        for i in moves.reads.into_iter().flatten() {
            let slot = self.slot(i);
            if !self.read(slot, needs) {
                return false;
            }
        }
        if moves.push {
            self.off = self.off.wrapping_add(7) & 7;
            let slot = self.slot(0);
            needs.written |= bit(slot);
            match self.fill.get(slot).copied() {
                Some(Fill::Entry) => needs.empty |= bit(slot),
                Some(Fill::Empty) => {}
                Some(Fill::Full) | None => return false,
            }
            self.set(slot, Fill::Full);
        }
        for i in moves.writes.into_iter().flatten() {
            let slot = self.slot(i);
            needs.written |= bit(slot);
            if loops && self.fill.get(slot) == Some(&Fill::Entry) {
                needs.full |= bit(slot);
            }
            self.set(slot, Fill::Full);
        }
        for _ in 0..moves.pops {
            let slot = self.slot(0);
            if !self.read(slot, needs) {
                return false;
            }
            self.set(slot, Fill::Empty);
            self.off = self.off.wrapping_add(1) & 7;
        }
        true
    }

    /// 相対の欄 `slot` を読む (入口のままなら、入口で埋まって値を読むことを前提にする)。
    #[flux_rs::spec(fn(&mut Self, usize, &mut Needs) -> bool)]
    pub(super) fn read(&mut self, slot: usize, needs: &mut Needs) -> bool {
        match self.fill.get(slot).copied() {
            Some(Fill::Entry) => {
                needs.full |= bit(slot);
                needs.loaded |= bit(slot);
                self.set(slot, Fill::Full);
                true
            }
            Some(Fill::Full) => true,
            Some(Fill::Empty) | None => false,
        }
    }

    /// 相対の欄 `slot` の埋まり方を `fill` にする。
    #[flux_rs::spec(fn(&mut Self, usize, Fill) -> ())]
    pub(super) fn set(&mut self, slot: usize, fill: Fill) {
        if let Some(at) = self.fill.get_mut(slot) {
            *at = fill;
        }
    }
}
