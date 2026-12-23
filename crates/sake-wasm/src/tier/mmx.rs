//! 最適化の段の MMX の入口と抜け道: MM レジスタを v128 の局所変数 (下の 64 ビット。上は決まらない) に置く。
//!
//! MM レジスタは x87 の物理的なレジスタの仮数なので、入口は状態の記憶の [`abi::X87`] から読む。倍精度で置いてあるレジスタ
//! ([`abi::X87_F64`]) を読むか、隠していない例外が待っていれば、周の最初の MMX の命令の前で参照実行器へ抜ける (参照実行器が
//! 80 ビットの形で書いた後は、このブロックで計算する)。抜け道は、書いたレジスタの仮数と符号・指数 (全て 1) を書き、
//! TOP と空きの印を MMX の命令の後の形にする。

use sake_ssa::ir::{Block, Effect, LiftedMmx, Step, Unit};
use wasm_encoder::{BlockType, Instruction};

use super::{DONE, Tier};
use crate::abi::{self, Code};
use crate::emit::at;

/// 命令の後の TOP と空きの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// 周の入口のまま。
    Entry,
    /// MMX の状態 (TOP が 0 で、全て空きでない)。
    Entered,
    /// EMMS の後 (TOP が 0 で、全て空き)。
    Emptied,
}

/// 命令 `op` の後の TOP と空きの印。
pub(super) const fn mark_of(op: LiftedMmx) -> Mark {
    if op.get().enters() { Mark::Entered } else { Mark::Emptied }
}

/// ブロックの MMX の見通しと局所変数 (翻訳の前に一度、作用を順に見て作る)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Plan {
    /// MMX の命令があるか (無ければ何も作らない)。
    pub(super) any: bool,
    /// 周の中で書くより前に読む MM レジスタ (入口で読む)。
    entry: u8,
    /// 周の中で書く MM レジスタ。
    written: u8,
    /// 最初の命令がメモリへ書くか。書けなければ TOP だけが 0 になるので、入口の TOP が 0 であることを確かめる。
    stores_first: bool,
    /// 周の終わりの TOP と空きの印。
    end: Mark,
    /// MM レジスタの v128 の局所変数 (読むか書くレジスタだけ。他は `u32::MAX` で、読めば module の検証で落ちる)。
    registers: [u32; 8],
    /// 作業用の i64 の局所変数 (書く 64 ビットとシフトの量)。
    pub(super) wide: u32,
    /// 入口の形と値を確かめたか (i32)。
    ok: u32,
}

/// 最適化の段の MMX の、翻訳の途中の状態。
#[derive(Clone, Copy, Debug)]
pub(super) struct State {
    /// ブロックの見通し。
    pub(super) plan: Plan,
    /// 今の位置の TOP と空きの印。
    pub(super) mark: Mark,
    /// 周の中でここまでに書いた MM レジスタ。
    dirty: u8,
    /// 周の中で入口の確かめを済ませたか。
    checked: bool,
}

/// 作用の MMX の命令。
pub(super) const fn step_of(effect: Effect) -> Option<LiftedMmx> {
    if let Effect::X87(step) = effect
        && let Unit::Mmx(op) = step.op
    {
        Some(op)
    } else {
        None
    }
}

impl Plan {
    /// ブロック `block` の見通し。局所変数はまだ割り当てない ([`Plan::place`])。
    ///
    /// # 契約
    /// - 後: 作用を順に見た、入口で読むレジスタ・書くレジスタ・最初の命令がメモリへ書くか・周の終わりの TOP と空きの印 @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    pub(super) fn new(block: &Block) -> Plan {
        let mut plan = Plan { any: false, entry: 0, written: 0, stores_first: false, end: Mark::Entry, registers: [u32::MAX; 8], wide: u32::MAX, ok: u32::MAX };
        for op in block.effects.iter().copied().filter_map(step_of) {
            if !plan.any {
                plan.stores_first = op.stored_bits().is_some();
            }
            plan.any = true;
            plan.entry |= op.reads() & !plan.written;
            plan.written |= written(op);
            plan.end = mark_of(op);
        }
        plan
    }

    /// v128 の局所変数の数 (読むか書くレジスタの数)。
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn vectors(&self) -> u32 {
        (self.entry | self.written).count_ones()
    }

    /// 局所変数を置く: v128 を `vector` から vectors 個、i64 を `wide`、i32 を `ok` に。
    #[flux_rs::spec(fn(Self, u32, u32, u32) -> Self)]
    pub(super) fn place(mut self, vector: u32, wide: u32, ok: u32) -> Plan {
        let mut next = vector;
        for (reg, slot) in (0u32..).zip(&mut self.registers) {
            if (self.entry | self.written) >> reg & 1 == 1 {
                *slot = next;
                next = next.saturating_add(1);
            }
        }
        self.wide = wide;
        self.ok = ok;
        self
    }
}

/// 命令 `op` の書く MM レジスタのビット。
#[flux_rs::spec(fn(LiftedMmx) -> u8)]
fn written(op: LiftedMmx) -> u8 {
    op.writes().map_or(0, |reg| 1u8 << (reg & 7))
}

impl State {
    /// 周の入口の状態。
    pub(super) const fn new(plan: Plan) -> State {
        State { plan, mark: Mark::Entry, dirty: 0, checked: false }
    }

    /// MM レジスタ `reg` の局所変数。
    #[flux_rs::spec(fn(&Self, sake_cpu::RegBits) -> u32)]
    pub(super) fn register(&self, reg: sake_cpu::RegBits) -> u32 {
        self.plan.registers.get(usize::from(reg & 7)).copied().unwrap_or(u32::MAX)
    }

    /// 命令 `op` を終えた。
    pub(super) fn done(&mut self, op: LiftedMmx) {
        self.mark = mark_of(op);
        self.dirty |= written(op);
    }
}

/// 状態の記憶の、物理的なレジスタ `reg` の位置。
#[flux_rs::spec(fn(u32) -> u32)]
const fn register_at(reg: u32) -> u32 {
    abi::X87.saturating_add(reg.saturating_mul(16))
}

impl Tier<'_> {
    /// 入口: 前提を確かめて (結果を ok に置く)、書くより前に読む MM レジスタを局所変数へ読む。
    ///
    /// # 契約
    /// - 後: MMX の命令があれば、ok を「隠していない例外が待っておらず、入口で読むレジスタが倍精度で置いてなく、最初の命令がメモリへ書くなら TOP が 0」にし、入口で読むレジスタの仮数を局所変数へ読む命令を足す @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(super) fn mmx_entry(&mut self) {
        let plan = self.mmx.plan;
        if !plan.any {
            return;
        }
        // 待っている隠していない例外と、読めない形のビットの和が 0 か。
        self.word(abi::X87_STATUS);
        self.word(abi::X87_CONTROL);
        self.konst(u32::MAX);
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.konst(0x3F);
        self.op(Instruction::I32And);
        if plan.entry != 0 {
            self.word(abi::X87_F64);
            self.konst(u32::from(plan.entry));
            self.op(Instruction::I32And);
            self.op(Instruction::I32Or);
        }
        if plan.stores_first {
            self.word(abi::X87_TOP);
            self.op(Instruction::I32Or);
        }
        self.op(Instruction::I32Eqz);
        self.op(Instruction::LocalSet(plan.ok));
        for (reg, local) in (0u32..).zip(plan.registers) {
            if plan.entry >> reg & 1 == 1 {
                self.konst(0);
                self.op(Instruction::V128Load64Zero(at(register_at(reg), 3)));
                self.op(Instruction::LocalSet(local));
            }
        }
    }

    /// 状態の記憶の 32 ビットの欄 `offset` を積む。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn word(&mut self, offset: u32) {
        self.konst(0);
        self.op(Instruction::I32Load(at(offset, 2)));
    }

    /// 周の中の最初の MMX の作用の前で、入口の確かめが成り立たなければ命令の前の状態で抜ける。
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32) -> ())]
    pub(super) fn mmx_enter(&mut self, before: Option<Step>, step: u32) {
        if self.mmx.checked {
            return;
        }
        self.mmx.checked = true;
        self.op(Instruction::LocalGet(self.mmx.plan.ok));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }

    /// 抜けるときに、書いた MM レジスタと TOP・空きの印を記憶へ書く。`step` が `None` なら周の入口。
    ///
    /// # 契約
    /// - 後: MMX の命令があれば、周の中でここまでに書いたレジスタと TOP・空きの印と、周を一度でも終えていれば前の周が書いた残りのレジスタと (周の中でまだ MMX の命令を終えていなければ) 周の終わりの TOP・空きの印を、記憶へ書く命令を足す @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(super) fn mmx_flush(&mut self, step: Option<Step>) {
        let State { plan, mark, dirty, checked: _ } = self.mmx;
        if !plan.any {
            return;
        }
        // 周の入口で抜ける道は、周の中の翻訳の途中の状態に依らない。
        let (mark, dirty) = if step.is_some() { (mark, dirty) } else { (Mark::Entry, 0) };
        self.mmx_write(mark, dirty);
        let carried = plan.written & !dirty;
        if self.loops && (carried != 0 || mark == Mark::Entry) {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            self.mmx_write(if mark == Mark::Entry { plan.end } else { Mark::Entry }, carried);
            self.op(Instruction::End);
        }
    }

    /// MM レジスタ `registers` と、TOP・空きの印 `mark` を記憶へ書く。
    #[flux_rs::spec(fn(&mut Self, Mark, u8) -> ())]
    fn mmx_write(&mut self, mark: Mark, registers: u8) {
        for (reg, local) in (0u32..).zip(self.mmx.plan.registers) {
            if registers >> reg & 1 == 1 {
                self.konst(0);
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::V128Store64Lane { memarg: at(register_at(reg), 3), lane: 0 });
                self.konst(0);
                self.konst(0xFFFF);
                self.op(Instruction::I32Store16(at(register_at(reg).saturating_add(8), 1)));
            }
        }
        if registers != 0 {
            self.konst(0);
            self.word(abi::X87_F64);
            self.konst(!u32::from(registers));
            self.op(Instruction::I32And);
            self.op(Instruction::I32Store(at(abi::X87_F64, 2)));
        }
        let empty = match mark {
            Mark::Entry => return,
            Mark::Entered => 0,
            Mark::Emptied => 0xFF,
        };
        for (offset, value) in [(abi::X87_TOP, 0), (abi::X87_EMPTY, empty)] {
            self.konst(0);
            self.konst(value);
            self.op(Instruction::I32Store(at(offset, 2)));
        }
    }
}
