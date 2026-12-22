//! x87 の命令の持ち上げ: メモリの相手は他の作用で読み (2・4 バイトは読み出し、8・10 バイトは広い読み出しと欄)、計算とメモリへの
//! 書き込みは [`Effect::X87`] (参照実行器の x87 の命令と同じ意味。隠していない例外を起こした命令は書かない)。待つ命令がメモリを読むなら、読む前に
//! [`Effect::X87Wait`] で待っている例外を確かめる (参照実行器は読む前に #MF で止まる)。
//!
//! 持ち上げるのは、最適化の段が翻訳したコードで計算できる命令 (精度・丸め・値の範囲が外れれば、その命令の前の状態で参照実行器へ
//! 抜ける): 32・64・80 ビットの浮動小数点数と整数の読み書き、ST(i) の読み書き、定数、四則、比べる命令と FXAM、符号・絶対値・
//! 平方根・整数への丸め、三角関数・対数・べき乗、FSCALE・FXTRACT・余り、FXCH、FCMOVcc、状態語・制御語の読み書き、FNCLEX、
//! FWAIT・FNOP。このうち値を 80 ビットのまま持つ形でしか計算できない命令は [`crate::ir::Lifted::wide`]。

use sake_cpu::f80::Integer;
use sake_cpu::inst::x87::{Operand, Real, StatusTo, X87};
use sake_cpu::inst::MemRef;
use sake_cpu::{Flags, Reg, RegRef, Width};

use super::Exec;
use crate::ir::{Bin, Effect, Lifted, Span, Unit, Value, X87Step};

/// メモリの相手の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    /// 2・4 バイト (一つの読み出し・書き込み)。
    Word(Width),
    /// 8 バイト (広い読み出しと欄・広い書き込み)。
    Quad,
    /// 10 バイト (広い読み出しと欄・広い書き込み)。
    Ten,
}

/// 相手 `operand` のメモリの番地の式と大きさ (ST(i) と持ち上げない形は `None`)。
///
/// # 契約
/// - 拒む: ST(i)・BCD なら `None`
/// - 後: 32 ビットの浮動小数点数と 16・32 ビットの整数は 2・4 バイト、64 ビットの浮動小数点数と整数は 8 バイト、80 ビットの浮動小数点数は 10 バイト
const fn memory(operand: Operand) -> Option<(MemRef, Size)> {
    match operand {
        Operand::Real(mem, Real::F32) | Operand::Int(mem, Integer::I32) => Some((mem, Size::Word(Width::W32))),
        Operand::Int(mem, Integer::I16) => Some((mem, Size::Word(Width::W16))),
        Operand::Real(mem, Real::F64) | Operand::Int(mem, Integer::I64) => Some((mem, Size::Quad)),
        Operand::Real(mem, Real::F80) => Some((mem, Size::Ten)),
        Operand::St(_) | Operand::Bcd(_) => None,
    }
}

/// 持ち上げる相手か (ST(i)、32・64・80 ビットの浮動小数点数、16・32・64 ビットの整数)。
///
/// # 契約
/// - 後: ST(i) か memory が Some を返す形なら真
const fn operand_lifted(operand: Operand) -> bool {
    matches!(operand, Operand::St(_)) || memory(operand).is_some()
}

/// 持ち上げる x87 の命令か ([`crate::support::support`] と [`Exec::x87`] が同じ表を使う)。
///
/// # 契約
/// - 後: 32・64・80 ビットの浮動小数点数・整数と ST(i) の FLD・FILD・FST・FIST・FISTTP・四則・比べる命令、定数、FTST、FXAM、FCOMI の形、FCHS・FABS・FSQRT・FRNDINT、三角関数、F2XM1・FYL2X・FYL2XP1・FPATAN、FSCALE・FXTRACT・FPREM・FPREM1、FNCLEX、FXCH、FCMOVcc、FNSTSW・FNSTCW・FLDCW、FWAIT・FNOP なら真 @test(support_matches_what_the_lifter_does)
#[must_use]
pub const fn lifted(op: X87) -> bool {
    match op {
        X87::Load(src) | X87::Arith { op: _, src } | X87::Compare { src, pops: _, unordered: _ } => operand_lifted(src),
        X87::Store { dst, pop: _, truncate: _ } => operand_lifted(dst),
        X87::Constant(_)
        | X87::ArithTo { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Unary(_)
        | X87::Examine
        | X87::Trig(_)
        | X87::Math(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::ClearExceptions
        | X87::Exchange(_)
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::Wait
        | X87::Nop => true,
        X87::StorePopQuiet(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::Legacy => false,
    }
}

/// 命令 `op` が読むメモリの番地の式と大きさ。
///
/// # 契約
/// - 拒む: メモリを読まない命令なら `None`
/// - 後: FLD・FILD・算術・比べる命令のメモリの相手の番地と大きさ、FLDCW は 2 バイト
const fn read_of(op: X87) -> Option<(MemRef, Size)> {
    match op {
        X87::Load(src) | X87::Arith { op: _, src } | X87::Compare { src, pops: _, unordered: _ } => memory(src),
        X87::LoadControl(mem) => Some((mem, Size::Word(Width::W16))),
        X87::Constant(_)
        | X87::Store { .. }
        | X87::StorePopQuiet(_)
        | X87::ArithTo { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Examine
        | X87::Unary(_)
        | X87::Trig(_)
        | X87::Math(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::Exchange(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Wait
        | X87::Nop
        | X87::Legacy => None,
    }
}

/// 命令 `op` が書くメモリの番地の式。
///
/// # 契約
/// - 拒む: メモリへ書かない命令なら `None`
/// - 後: FST・FIST のメモリの相手と、FNSTSW・FNSTCW のメモリの形の番地の式
const fn write_of(op: X87) -> Option<MemRef> {
    match op {
        X87::Store { dst, pop: _, truncate: _ } => match memory(dst) {
            Some((mem, _)) => Some(mem),
            None => None,
        },
        X87::StoreStatus(StatusTo::Mem(mem)) | X87::StoreControl(mem) => Some(mem),
        X87::Load(_)
        | X87::Constant(_)
        | X87::StorePopQuiet(_)
        | X87::Arith { .. }
        | X87::ArithTo { .. }
        | X87::Compare { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Examine
        | X87::Unary(_)
        | X87::Trig(_)
        | X87::Math(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::Exchange(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::MoveIf { .. }
        | X87::StoreStatus(StatusTo::Ax)
        | X87::LoadControl(_)
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Wait
        | X87::Nop
        | X87::Legacy => None,
    }
}

impl Exec<'_> {
    /// 番地 `addr` の 8 バイトを一つのアクセスで読んだ二つの 32 ビットの欄 (下位から)。
    ///
    /// # 契約
    /// - 後: 8 バイトの広い読み出しと、欄 0・1 の読み出しの作用を足し、その二つの値 @test(x87_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Value) -> [Value; 2])]
    pub(super) fn quad(&mut self, addr: Value) -> [Value; 2] {
        let of = self.b.effect(Effect::LoadWide { addr, span: Span::Eight });
        [self.b.yielding(Effect::LoadLane { of, lane: 0 }), self.b.yielding(Effect::LoadLane { of, lane: 1 })]
    }

    /// 番地 `addr` の 10 バイトを一つのアクセスで読んだ三つの 32 ビットの欄 (下位から。三つ目は 16 ビットの値)。
    ///
    /// # 契約
    /// - 後: 10 バイトの広い読み出しと、欄 0・1・2 の読み出しの作用を足し、その三つの値 (三つ目は下位 16 ビットだけ) @test(x87_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Value) -> [Value; 3])]
    fn ten(&mut self, addr: Value) -> [Value; 3] {
        let of = self.b.effect(Effect::LoadWide { addr, span: Span::Ten });
        let [low, high, top] = [0, 1, 2].map(|lane| self.b.yielding(Effect::LoadLane { of, lane }));
        let mask = self.b.c(0xFFFF);
        [low, high, self.b.bin(Bin::And, top, mask)]
    }

    /// x87 の命令 `op` (番地 `at`、`len` バイト) を写す。持ち上げない命令なら何も足さずに偽。
    ///
    /// # 契約
    /// - 後: 持ち上げる命令なら、(待つ命令がメモリを読むなら待つ確かめと) 読み出しの作用、計算 (書く命令は書く番地つき) の作用を足し、値を返す命令なら EFLAGS の STATUS のビットか AX へ入れて真。持ち上げない命令なら何も足さずに偽 @test(x87_blocks_match_the_reference)
    /// - 変える: self.b, self.next, self.flags
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (命令を持ち上げるだけ)
    #[flux_rs::spec(fn(&mut Self, X87, u32, u8) -> bool)]
    pub(super) fn x87(&mut self, op: X87, at: u32, len: u8) -> bool {
        let Some(lifted) = Lifted::new(op) else {
            return false;
        };
        let zero = self.b.c(0);
        let mut offset = zero;
        let src = match read_of(op) {
            Some((mem, size)) => {
                if op.waits() {
                    self.b.effect(Effect::X87Wait);
                }
                offset = self.offset(self.old, mem);
                let base = self.segment(mem.seg);
                let addr = self.b.bin(Bin::Add, base, offset);
                match size {
                    Size::Word(width) => [self.b.load(width, addr), zero, zero],
                    Size::Quad => {
                        let [low, high] = self.quad(addr);
                        [low, high, zero]
                    }
                    Size::Ten => self.ten(addr),
                }
            }
            None => [zero; 3],
        };
        let addr = match write_of(op) {
            Some(mem) => {
                offset = self.offset(self.old, mem);
                let base = self.segment(mem.seg);
                self.b.bin(Bin::Add, base, offset)
            }
            None => zero,
        };
        // EFLAGS を読むのは FCMOVcc だけ: ほかの命令に入口の EFLAGS を渡すと、遅延したフラグを毎回作ることになる。
        let flags = if matches!(op, X87::MoveIf { .. }) { self.flags.old() } else { zero };
        let step = X87Step { op: Unit::X87(lifted), at, len, src, offset, addr, flags };
        if step.yields() {
            let value = self.b.yielding(Effect::X87(step));
            // 値を返すのは FCOMI の形 (STATUS のビット) と FNSTSW AX (状態語) だけ (X87Step::yields)。
            if matches!(op, X87::CompareFlags { .. }) {
                self.flags.set(self.b, Flags::STATUS, value);
            } else {
                self.set_part(RegRef::low(Width::W16, Reg::Eax), value);
            }
        } else {
            self.b.effect(Effect::X87(step));
        }
        true
    }
}
