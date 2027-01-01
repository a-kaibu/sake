//! 最適化の段の遅延したフラグ: statepoint の EFLAGS を書き方 ([`flags_write`]) のとおりに記憶へ書き、入口で
//! 要る状態フラグを `env.flags` で作る。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::demand::{FlagsWrite, flags_write, writes_prior};
use sake_ssa::ir::Step;
use wasm_encoder::Instruction;

use super::{ENTRY_FLAGS, Tier, at_state};
use crate::abi;

impl Tier<'_> {
    /// 遅延した形 `lazy` の EFLAGS の値を `env.flags` で作り、スタックに積む。
    ///
    /// # 契約
    /// - 前: 形の引数 (a・b・prior) は計算してある @caller
    /// - 後: フラグの値を積む命令を足す @test(joined_programs_match_the_reference)
    pub(super) fn reconstruct(&mut self, lazy: sake_ssa::ir::Lazy<sake_ssa::ir::LazyOp>) {
        self.konst(lazy.op.code());
        self.value(lazy.a);
        self.value(lazy.b);
        self.value(lazy.prior);
        self.op(Instruction::Call(self.flags));
    }

    /// SUB か論理演算の遅延した形 `lazy` の CF を引数から作り、前の EFLAGS の CF をそれに替えた値を積む。ほかの
    /// ビットは前の EFLAGS のまま。
    ///
    /// # 契約
    /// - 前: 形の引数 (a・b と、書くなら prior) は計算してある。演算は SUB か論理演算で CF を残さない @caller
    /// - 後: 値を積む命令を足す @test(a_loop_that_reads_only_the_carry_matches_the_reference)
    pub(super) fn with_carry(&mut self, lazy: sake_ssa::ir::Lazy<sake_ssa::ir::LazyOp>) {
        if writes_prior(self.block, lazy) {
            self.value(lazy.prior);
        } else {
            self.op(Instruction::LocalGet(ENTRY_FLAGS));
        }
        self.konst(!sake_cpu::Flags::CF);
        self.op(Instruction::I32And);
        if lazy.op.kind == sake_ssa::ir::LazyKind::Sub {
            let mask = lazy.op.width.mask();
            for value in [lazy.a, lazy.b] {
                self.value(value);
                self.konst(mask);
                self.op(Instruction::I32And);
            }
            // CF は借り: a < b (符号なし)。真は 1 で、CF はビット 0。
            self.op(Instruction::I32LtU);
            self.op(Instruction::I32Or);
        }
    }

    /// 命令 `step` の後の EFLAGS を書き方 ([`flags_write`]) のとおりに記憶へ書く: 入口のままなら書かず (周を
    /// 繰り返すブロックでは周の入口の EFLAGS を書く)、
    /// 遅延した形なら演算と引数 (と、要るなら前の EFLAGS) を、値なら値と「遅延していない」を書く。値は
    /// 計算してある。
    ///
    /// # 契約
    /// - 前: 書くのに要る値 (state_uses) は計算してある @caller
    /// - 後: Unchanged なら何も足さない (周を繰り返すブロックなら store_loop_flags)。Lazy なら (writes_prior なら前の EFLAGS を、周を繰り返すブロックで writes_prior でなければ周の入口の EFLAGS の局所変数を EFLAGS の欄へ) 演算の番号と a・b を書く命令、Value なら値を EFLAGS の欄へ、0 を LAZY_OP へ書く命令を足す @test(a_fault_after_an_unchanged_statepoint_writes_the_flags_the_loop_made) @test(a_fault_after_a_lazy_statepoint_writes_the_flags_the_loop_made)
    pub(super) fn store_flags(&mut self, step: &Step) {
        // 周を繰り返すブロックでは、周の入口の EFLAGS が記憶の値 (ブロックの入口) より進んでいることがある。
        let looped = self.loops && self.loop_flags != FlagsWrite::Unchanged;
        match flags_write(self.block, step) {
            FlagsWrite::Unchanged => {
                if looped {
                    self.store_loop_flags();
                }
            }
            FlagsWrite::Lazy(lazy) => {
                if writes_prior(self.block, lazy) {
                    self.store_word(abi::FLAGS, lazy.prior);
                } else if looped {
                    // 前の EFLAGS は状態フラグの外で周の入口と等しい。周の入口の EFLAGS の局所変数は、どの書き方
                    // でも状態フラグの外が正しい (状態フラグは演算が全て決める)。
                    self.konst(0);
                    self.op(Instruction::LocalGet(ENTRY_FLAGS));
                    self.op(Instruction::I32Store(at_state(abi::FLAGS)));
                }
                self.konst(0);
                self.konst(lazy.op.code());
                self.op(Instruction::I32Store(at_state(abi::LAZY_OP)));
                self.store_word(abi::LAZY_A, lazy.a);
                self.store_word(abi::LAZY_B, lazy.b);
            }
            FlagsWrite::Value(value) => {
                self.store_word(abi::FLAGS, value);
                self.konst(0);
                self.konst(0);
                self.op(Instruction::I32Store(at_state(abi::LAZY_OP)));
            }
        }
    }

    /// 入口の EFLAGS の要るビット `need` に状態フラグがあれば、記憶の遅延したフラグを `env.flags` で作って
    /// 入口の EFLAGS の局所変数に置く。要る状態フラグが CF だけなら、CF を残す演算 (CF は記憶の EFLAGS の欄に
    /// ある) のときは作らない。記憶は変えない (遅延したまま)。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn materialize_entry(&mut self, need: u32) {
        let status = need & sake_cpu::Flags::STATUS;
        if status == 0 {
            return;
        }
        self.konst(0);
        self.op(Instruction::I32Load(at_state(abi::LAZY_OP)));
        self.op(Instruction::LocalTee(self.status));
        if status == sake_cpu::Flags::CF {
            // CF を決める演算の番号は奇数 (sake_ssa::ir::LazyOp::code)。
            self.konst(1);
            self.op(Instruction::I32And);
        }
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.op(Instruction::LocalGet(self.status));
        self.konst(0);
        self.op(Instruction::I32Load(at_state(abi::LAZY_A)));
        self.konst(0);
        self.op(Instruction::I32Load(at_state(abi::LAZY_B)));
        self.op(Instruction::LocalGet(ENTRY_FLAGS));
        self.op(Instruction::Call(self.flags));
        self.op(Instruction::LocalSet(ENTRY_FLAGS));
        self.op(Instruction::End);
    }

    /// 周の入口で抜けるとき、周を繰り返した後 (前の周までの命令の数が 0 でない) なら、周の入口の EFLAGS を
    /// 最後の statepoint の書き方 ([`Tier::loop_flags`]) のとおりに局所変数から記憶へ書く。値そのもの (と、
    /// 本筋が値そのものを読む遅延した形) は入口の EFLAGS の局所変数と「遅延していない」を、遅延した形は演算
    /// の番号と a・b の局所変数 (と、要るなら前の EFLAGS) を書く。周を繰り返さないブロックと、入口のまま
    /// 残るブロックは何も足さない。
    pub(super) fn store_loop_flags(&mut self) {
        if !self.loops || self.loop_flags == FlagsWrite::Unchanged {
            return;
        }
        self.op(Instruction::LocalGet(super::DONE));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        let lazy = match self.loop_flags {
            FlagsWrite::Lazy(lazy) if !self.loop_full => Some(lazy),
            FlagsWrite::Lazy(_) | FlagsWrite::Value(_) | FlagsWrite::Unchanged => None,
        };
        if lazy.is_none_or(|lazy| writes_prior(self.block, lazy)) {
            self.konst(0);
            self.op(Instruction::LocalGet(ENTRY_FLAGS));
            self.op(Instruction::I32Store(at_state(abi::FLAGS)));
        }
        self.konst(0);
        self.konst(lazy.map(|lazy| lazy.op.code()).absent(Absent::Omitted, 0));
        self.op(Instruction::I32Store(at_state(abi::LAZY_OP)));
        if lazy.is_some() {
            for (local, offset) in [(self.loop_a, abi::LAZY_A), (self.loop_b, abi::LAZY_B)] {
                self.konst(0);
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::I32Store(at_state(offset)));
            }
        }
        self.op(Instruction::End);
    }
}
