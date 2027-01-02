//! x87 の値をメモリへ書く。

use sake_isa::Fraction;
use sake_cpu::Width;
use sake_cpu::f80::Integer;
use sake_cpu::fpu::LazyC1;
use sake_cpu::inst::x87::{Operand, Real};
use sake_ssa::ir::{Span, Step, Value};
use wasm_encoder::Instruction;
use crate::tier::x87::{C1, Second, Track};
use crate::tier::Tier;
use super::extended::Argument;
use crate::abi::{self, Code};
use crate::float::Op;
use super::{Bytes, Mode};

impl Tier<'_> {
    /// 80 ビットの形で `op` を ST(0) (`second` なら ST(1) も) に施した新しい値の組。命令が書く条件の符号は `changed`。
    ///
    /// # 契約
    /// - 後: 計算して、PE と `changed` のビットを状態語へ入れる命令を足し、`next` の C1 を状態語のビットにし、値の組を返す @test(wide_instructions_stay_in_the_module_at_every_precision_and_rounding)
    #[flux_rs::spec(fn(&mut Self, (Op, bool, u16), &Track, &mut Track, Option<Step>, u32) -> u32)]
    pub(super) fn x87_calculated(&mut self, (op, second, changed): (Op, bool, u16), old: &Track, next: &mut Track, before: Option<Step>, step: u32) -> u32 {
        let a = self.x87_st(old, 0);
        let b = if second { Argument::Local(self.x87_st(old, 1)) } else { Argument::Zero };
        let value = self.x87_computed(op, [Argument::Local(a), b], before, step);
        self.x87_answered(changed);
        Self::x87_known_c1(next);
        value
    }

    /// 積んである i32 の下位 2 バイト (状態語か制御語) を番地 `addr` へ書く。
    #[flux_rs::spec(fn(&mut Self, Value, Option<Step>, u32, Step, Track) -> ())]
    pub(super) fn x87_store_word(&mut self, addr: Value, before: Option<Step>, step: u32, after: Step, next: Track) {
        let word = self.x87.locals.tmp[1];
        self.op(Instruction::LocalSet(word));
        self.unit_store(addr, Bytes::Word(Width::W16, word), before, step, after, |tier| tier.x87.track = next);
    }

    /// メモリへ書く値 `bytes` を番地 `addr` へ書く。x87 か MMX の翻訳の途中の状態は、失敗の抜け道の後に
    /// `done` が命令の後にする。書いた値が `fwd` に入った 8 バイトなら転送に使えるように番地を記し、
    /// ほかの書き込みは転送を忘れる (別名の頁で前の番地を変えうる)。
    #[flux_rs::spec(fn<F>(&mut Self, Value, Bytes, Option<Step>, u32, Step, F) -> ())]
    pub(in crate::tier::effect) fn unit_store<F: Fn(&mut Self)>(&mut self, addr: Value, bytes: Bytes, before: Option<Step>, step: u32, after: Step, done: F) {
        self.forwarded = match bytes {
            Bytes::Quad(value) if value == self.x87.locals.fwd => Some(addr),
            Bytes::Word(..) | Bytes::Quad(_) | Bytes::Ten(_) => None,
        };
        let (access, len) = match bytes {
            Bytes::Word(width, value) => (crate::fast::Access::Store(width, value), width.bytes()),
            Bytes::Quad(value) => (crate::fast::Access::StoreWide(Span::Eight, crate::fast::Wide::Halves([value, value])), 8),
            Bytes::Ten(value) => (crate::fast::Access::StoreTen { significand: value, exponent: self.x87.locals.exponent(value) }, 10),
        };
        self.open_fast(access, addr);
        self.konst(0);
        match bytes {
            Bytes::Word(width, value) => {
                self.op(Instruction::LocalGet(value));
                self.op(match width {
                    Width::W8 => Instruction::I32Store8(crate::emit::at(abi::SCRATCH, 0)),
                    Width::W16 => Instruction::I32Store16(crate::emit::at(abi::SCRATCH, 1)),
                    Width::W32 => Instruction::I32Store(crate::emit::at(abi::SCRATCH, 2)),
                });
            }
            Bytes::Quad(value) => {
                self.op(Instruction::LocalGet(value));
                self.op(Instruction::I64Store(crate::fast::at_scratch(0)));
            }
            Bytes::Ten(value) => {
                self.op(Instruction::LocalGet(value));
                self.op(Instruction::I64Store(crate::fast::at_scratch(0)));
                self.konst(0);
                self.op(Instruction::LocalGet(self.x87.locals.exponent(value)));
                self.op(Instruction::I32Store16(crate::emit::at(abi::SCRATCH.saturating_add(8), 1)));
            }
        }
        self.transfer_with(addr, len, before, step, after, &done);
        crate::fast::close(&mut self.code);
        done(self);
    }

    /// FST・FIST のメモリの相手 `dst` へ書く値を作る (ST(0) は `value`)。C1 を `next` に入れる。
    ///
    /// # 契約
    /// - 後: 80 ビットの形の m80 は値の組のまま。倍精度の形の m64 は値のビット (C1 = 0)。m32 は single_ok を確かめ、単精度へ丸めた値が最小の正規化数より大きい正規化数か 0 からの 0 でなければ抜け、C1 は単精度への丸め。整数は pe を確かめて RC (FISTTP は 0 への切り捨て) で丸め、範囲の外なら抜け、C1 は整数への変換。書く値を返す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, Operand, Fraction, u32, &mut Track, Option<Step>, u32) -> Bytes)]
    pub(super) fn x87_stored(&mut self, dst: Operand, fraction: Fraction, value: u32, next: &mut Track, before: Option<Step>, step: u32) -> Bytes {
        if self.x87.plan.form.extended() {
            if matches!(dst, Operand::Real(_, Real::F80)) {
                return Bytes::Ten(value);
            }
            Self::x87_known_c1(next);
            return self.x87_extended_stored(dst, fraction, value, before, step);
        }
        let l = self.x87.locals;
        let (word, wide, fwd) = (l.tmp[1], l.wide[0], l.fwd);
        match dst {
            Operand::Real(_, Real::F64) => {
                // 書いた値は転送に使えるように fwd へ置く (書き込みが成功した道では、メモリの内容が fwd と同じ)。
                self.op(Instruction::LocalGet(value));
                self.op(Instruction::I64ReinterpretF64);
                self.op(Instruction::LocalSet(fwd));
                Bytes::Quad(fwd)
            }
            Operand::Real(_, Real::F32) => {
                self.x87_mode(Mode::Single, before, step);
                self.op(Instruction::LocalGet(value));
                self.x87_single_above_min(word);
                self.x87_is_zero(value);
                self.op(Instruction::I32Or);
                self.op(Instruction::I32Eqz);
                self.exit_if(before, step, Code::Interpret);
                next.c1 = C1::Lazy { op: LazyC1::Single, a: value, b: Second::Fixed(0) };
                Bytes::Word(Width::W32, word)
            }
            Operand::Int(_, integer) => {
                // 0 への切り捨て (FISTTP) も正確でなければ PE を立てるので、どちらも pe を確かめる。
                self.x87_mode(Mode::Precise, before, step);
                let rc = if fraction == Fraction::Cut { Second::Fixed(3) } else { Second::Rc(self.x87_rc()) };
                let real = self.x87_fresh();
                self.x87_rounded(value, rc, real);
                let (low, high) = match integer {
                    Integer::I16 => (-32_768.0, 32_767.0),
                    Integer::I32 => (-2_147_483_648.0, 2_147_483_647.0),
                    Integer::I64 => (-9_223_372_036_854_775_808.0, 9_223_372_036_854_774_784.0),
                };
                self.op(Instruction::LocalGet(real));
                self.op(Instruction::F64Const(low.into()));
                self.op(Instruction::F64Ge);
                self.op(Instruction::LocalGet(real));
                self.op(Instruction::F64Const(high.into()));
                self.op(Instruction::F64Le);
                self.op(Instruction::I32And);
                self.op(Instruction::I32Eqz);
                self.exit_if(before, step, Code::Interpret);
                next.c1 = C1::Lazy { op: LazyC1::Int(integer), a: value, b: rc };
                self.op(Instruction::LocalGet(real));
                self.op(Instruction::I64TruncF64S);
                self.op(Instruction::LocalSet(fwd));
                match integer {
                    Integer::I64 => Bytes::Quad(fwd),
                    Integer::I16 | Integer::I32 => {
                        self.op(Instruction::LocalGet(fwd));
                        self.op(Instruction::I32WrapI64);
                        self.op(Instruction::LocalSet(word));
                        Bytes::Word(if integer == Integer::I16 { Width::W16 } else { Width::W32 }, word)
                    }
                }
            }
            // 80 ビットの形でしか書かない形 (m80) は先に抜け、持ち上げない形 (BCD) は Lifted が包まず、ST(i) は呼ぶ側が分ける。来れば命令の前で抜ける。
            Operand::Real(_, Real::F80) | Operand::Bcd(_) | Operand::St(_) => {
                self.exit(before, step, Code::Interpret);
                Bytes::Quad(wide)
            }
        }
    }

    /// f64 の局所変数 `value` を丸めの方向 `rc` で整数へ丸めた値を f64 の局所変数 `real` へ置く。
    #[flux_rs::spec(fn(&mut Self, u32, Second, u32) -> ())]
    pub(super) fn x87_rounded(&mut self, value: u32, rc: Second, real: u32) {
        self.op(Instruction::LocalGet(value));
        self.op(match rc {
            Second::Fixed(3) => Instruction::F64Trunc,
            Second::Rc(_) | Second::Value(_) | Second::Fixed(_) => Instruction::F64Nearest,
        });
        self.op(Instruction::LocalSet(real));
        if let Second::Rc(rc) = rc {
            for (way, code) in [(Instruction::F64Floor, 1u32), (Instruction::F64Ceil, 2), (Instruction::F64Trunc, 3)] {
                self.op(Instruction::LocalGet(value));
                self.op(way);
                self.op(Instruction::LocalGet(real));
                self.op(Instruction::LocalGet(rc));
                self.konst(code);
                self.op(Instruction::I32Eq);
                self.op(Instruction::Select);
                self.op(Instruction::LocalSet(real));
            }
        }
    }
}
