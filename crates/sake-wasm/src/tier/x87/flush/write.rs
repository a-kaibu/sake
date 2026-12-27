//! x87 の状態を書き戻す。

use sake_cpu::fpu::C1 as C1_BIT;
use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};
use crate::tier::x87::{C1, Fill, Second, Track};
use crate::abi::self;
use crate::tier::{DONE, Tier};
use super::{Written, state};

impl Tier<'_> {
    /// 値の局所変数 `value` を相対の欄 `slot` の物理的なレジスタへその形で書き、書いた欄を `written` に足す
    /// ([`abi::X87_F64`] のビットは [`Tier::x87_mark_written`] が合わせる)。
    #[flux_rs::spec(fn(&mut Self, u32, u32, Written) -> Written)]
    pub(super) fn x87_store_slot(&mut self, slot: u32, value: u32, written: Written) -> Written {
        self.x87_reg_at(slot);
        self.op(Instruction::LocalGet(value));
        if self.x87.plan.form.extended() {
            self.op(Instruction::I64Store(state(abi::X87, 3)));
            self.x87_reg_at(slot);
            self.op(Instruction::LocalGet(self.x87.locals.exponent(value)));
            self.op(Instruction::I32Store16(state(abi::X87.saturating_add(8), 1)));
        } else {
            self.op(Instruction::F64Store(state(abi::X87, 3)));
        }
        Written(written.0 | 1u8.unbounded_shl(slot))
    }

    /// 欄 `written` の物理的なレジスタを、書いた形 (倍精度か 80 ビット) で置いたことにする。
    #[flux_rs::spec(fn(&mut Self, Written) -> ())]
    pub(super) fn x87_mark_written(&mut self, written: Written) {
        let Written(mask) = written;
        if mask == 0 {
            return;
        }
        self.konst(0);
        self.konst(0);
        self.op(Instruction::I32Load(state(abi::X87_F64, 2)));
        self.x87_rotated(mask);
        if self.x87.plan.form.extended() {
            self.konst(u32::MAX);
            self.op(Instruction::I32Xor);
            self.op(Instruction::I32And);
        } else {
            self.op(Instruction::I32Or);
        }
        self.op(Instruction::I32Store(state(abi::X87_F64, 2)));
    }

    /// 抜けるときに x87 の状態を記憶へ書く。`step` が `None` (周の入口) なら、前の周の終わりの状態 (局所変数の home などに
    /// 写してある) を、周を一度でも終えたときだけ書く。
    ///
    /// # 契約
    /// - 後: x87 の作用があれば、今の位置 (周の入口なら前の周の終わり) の x87 の状態 (周の中で書いた欄、空きの印、TOP、状態語、C1、FIP、制御語) を記憶へ書く命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    pub(in crate::tier) fn x87_flush(&mut self, step: Option<Step>) {
        if !self.x87.plan.any {
            return;
        }
        if step.is_some() {
            let track = self.x87.track;
            self.x87_write(track);
        } else {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            self.x87_write(Track::START);
            self.op(Instruction::End);
        }
    }

    /// 分かっていること `track` の位置の x87 の状態を記憶へ書く。
    pub(super) fn x87_write(&mut self, track: Track) {
        let plan = self.x87.plan;
        let l = self.x87.locals;
        let loops = self.loops;
        let mut carried = Vec::new();
        let mut stored = Written(0);
        for (slot, (value, home)) in (0u32..).zip(track.value.into_iter().zip(l.home)) {
            let b = 1u8 << slot;
            match value {
                Some(value) => stored = self.x87_store_slot(slot, value, stored),
                None if loops && plan.needs.written & b != 0 => carried.push((slot, home)),
                None => {}
            }
        }
        self.x87_mark_written(stored);
        // 周の中でまだ書いていない欄は、前の周が書いていれば (周を一度でも終えていれば) home の値。
        if !carried.is_empty() {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            let mut written = Written(0);
            for (slot, home) in carried {
                written = self.x87_store_slot(slot, home, written);
            }
            self.x87_mark_written(written);
            self.op(Instruction::End);
        }
        // 空きの印: 分かっている欄だけ変える。
        let (mut known, mut empty) = (0u8, 0u8);
        for (slot, fill) in (0u32..).zip(track.fill) {
            let b = 1u8 << slot;
            match fill {
                Fill::Entry => {}
                Fill::Full => known |= b,
                Fill::Empty => {
                    known |= b;
                    empty |= b;
                }
            }
        }
        if known != 0 {
            self.konst(0);
            self.konst(0);
            self.op(Instruction::I32Load(state(abi::X87_EMPTY, 2)));
            self.x87_rotated(known);
            self.konst(u32::MAX);
            self.op(Instruction::I32Xor);
            self.op(Instruction::I32And);
            self.x87_rotated(empty);
            self.op(Instruction::I32Or);
            self.op(Instruction::I32Store(state(abi::X87_EMPTY, 2)));
        }
        if track.off != 0 {
            self.konst(0);
            self.op(Instruction::LocalGet(l.top));
            self.konst(u32::from(track.off));
            self.op(Instruction::I32Add);
            self.konst(7);
            self.op(Instruction::I32And);
            self.op(Instruction::I32Store(state(abi::X87_TOP, 2)));
        }
        if plan.status {
            self.konst(0);
            self.op(Instruction::LocalGet(l.sw));
            if track.c1 == C1::Zero {
                self.konst(!u32::from(C1_BIT));
                self.op(Instruction::I32And);
            }
            self.op(Instruction::I32Store(state(abi::X87_STATUS, 2)));
            self.x87_write_c1(track.c1);
        }
        if plan.ip {
            self.konst(0);
            match track.ip {
                Some(ip) => self.konst(ip),
                None => self.op(Instruction::LocalGet(l.ip)),
            }
            self.op(Instruction::I32Store(state(abi::X87_IP, 2)));
        }
        if plan.control {
            self.konst(0);
            self.op(Instruction::LocalGet(l.cw));
            self.op(Instruction::I32Store(state(abi::X87_CONTROL, 2)));
        }
    }

    /// 遅延した C1 の欄 ([`abi::X87_C1`]・A・B) を書く。
    pub(super) fn x87_write_c1(&mut self, c1: C1) {
        let l = self.x87.locals;
        self.konst(0);
        match c1 {
            C1::Zero => self.konst(0),
            C1::Lazy { op, .. } => self.konst(op.code()),
            C1::Entry => self.op(Instruction::LocalGet(l.kind)),
        }
        self.op(Instruction::I32Store(state(abi::X87_C1, 2)));
        match c1 {
            C1::Zero => {}
            C1::Lazy { op: _, a, b } => {
                self.konst(0);
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::F64Store(state(abi::X87_C1_A, 3)));
                self.konst(0);
                self.x87_second(b);
                self.op(Instruction::I64Store(state(abi::X87_C1_B, 3)));
            }
            C1::Entry => {
                for (local, offset) in [(l.c1_a, abi::X87_C1_A), (l.c1_b, abi::X87_C1_B)] {
                    self.konst(0);
                    self.op(Instruction::LocalGet(local));
                    self.op(Instruction::I64Store(state(offset, 3)));
                }
            }
        }
    }

    /// 遅延した C1 の二つ目の値のビット (i64) を積む。
    pub(super) fn x87_second(&mut self, b: Second) {
        match b {
            Second::Value(local) => {
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::I64ReinterpretF64);
            }
            Second::Rc(local) => {
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::I64ExtendI32U);
            }
            Second::Fixed(value) => self.op(Instruction::I64Const(i64::from(value))),
        }
    }
}
