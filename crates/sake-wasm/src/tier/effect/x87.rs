//! 最適化の段の x87 の命令 ([`Effect::X87`](sake_ssa::ir::Effect::X87)): ST(i) は相対の欄の f64 の局所変数
//! ([`crate::tier::x87`])。速い経路の条件 (モジュールの説明) が外れれば、命令の前の状態で参照実行器へ抜ける。

mod calc;
mod extended;

use sake_cpu::Width;
use sake_cpu::f80::{Function, Integer, Math};
use sake_cpu::fpu::{C0, C1 as C1_BIT, C2, C3, CONDITIONS, EXCEPTIONS, LazyC1, STACK_FAULT};
use sake_cpu::inst::x87::{Arith, Constant, Operand, Real, StatusTo, X87};
use sake_ssa::ir::{Lifted, Span, Step, Value, X87Step};
use wasm_encoder::Instruction;

use super::super::x87::{C1, Needs, Second, Track};
use super::super::{Tier, local};
use self::extended::Argument;
use crate::abi::{self, Code};
use crate::float::{Op, STATUS, STATUS_SHIFT};

/// 結果が 0 で正確なのはどの入力が 0 のときか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZeroFrom {
    /// いつでも (足し算・引き算・平方根)。
    Any,
    /// どちらかの f64 の局所変数が 0 (掛け算)。
    Either(u32, u32),
    /// 一つ目の f64 の局所変数 (割られる数) が 0 (割り算)。
    First(u32),
}

/// 速い経路の条件の局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 四則と平方根 (arith_ok)。
    Arith,
    /// FST m32 (single_ok)。
    Single,
    /// FIST・FRNDINT (pe)。
    Precise,
}

/// メモリへ書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bytes {
    /// i32 の局所変数の下位 2・4 バイト。
    Word(Width, u32),
    /// i64 の局所変数の 8 バイト。
    Quad(u32),
    /// 80 ビットの値の組 (仮数の i64 の局所変数) の 10 バイト。
    Ten(u32),
}

/// 倍精度の符号を除くビット。
const MAGNITUDE: i64 = i64::MAX;
/// 最小の正規化数より一つ大きい値のビット。
const ABOVE_MIN: i64 = 0x0010_0000_0000_0001;
/// 無限大のビット。
const INFINITY: i64 = 0x7FF0_0000_0000_0000;
/// 単精度の指数のビット。
const SINGLE_EXPONENT: u32 = 0x7F80_0000;
/// 倍精度の指数のビット。
const DOUBLE_EXPONENT: i64 = 0x7FF0_0000_0000_0000;
/// 単精度の正規化数の指数のビットから最小の指数 (0x0080_0000) を引いた値が下回る数 (指数の全て 1 を除く)。
const SINGLE_NORMALS: u32 = 0x7F00_0000;
const _: () = assert!(SINGLE_NORMALS == SINGLE_EXPONENT - 0x0080_0000);
/// 倍精度の正規化数の指数のビットから最小の指数 (1 << 52) を引いた値が下回る数。
const DOUBLE_NORMALS: i64 = 0x7FE0_0000_0000_0000;
const _: () = assert!(DOUBLE_NORMALS == DOUBLE_EXPONENT - (1 << 52));
/// 倍精度で正確に表せる整数の範囲 (-2^53 から 2^53) を 0 から始まるように足す数と、その幅。
const EXACT_BIAS: i64 = 0x0020_0000_0000_0000;
const EXACT_SPAN: i64 = 0x0040_0000_0000_0000;
const _: () = assert!(EXACT_BIAS == 1 << 53 && EXACT_SPAN == 1 << 54);
/// 状態語の条件の符号 C3・C2・C0。
const CONDITION: u16 = 0x4500;
const _: () = assert!(CONDITION == C3 | C2 | C0);
/// EFLAGS の CF と ZF。
const CF_ZF: u32 = 0x41;
const _: () = assert!(CF_ZF == sake_cpu::Flags::CF | sake_cpu::Flags::ZF);

/// # 契約
/// - 後: 演算 `op` (a が ST(0) か行き先) の遅延した C1 の演算と、施す順の二つの局所変数 (逆の形は入れ替える) @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
///
/// 篩型で絞らない: 局所変数の番号はどの値でも (並べ替えて返すだけ)
#[flux_rs::spec(fn(Arith, u32, u32) -> (LazyC1, u32, u32))]
const fn ordered(op: Arith, a: u32, b: u32) -> (LazyC1, u32, u32) {
    match op {
        Arith::Add => (LazyC1::Add, a, b),
        Arith::Mul => (LazyC1::Mul, a, b),
        Arith::Sub => (LazyC1::Sub, a, b),
        Arith::SubR => (LazyC1::Sub, b, a),
        Arith::Div => (LazyC1::Div, a, b),
        Arith::DivR => (LazyC1::Div, b, a),
    }
}

impl Tier<'_> {
    /// 新しい f64 の局所変数。
    ///
    /// # 契約
    /// - 後: 次の新しい f64 の局所変数 (見通しが数えた数の中)
    /// - 変える: self.x87
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    const fn x87_fresh(&mut self) -> u32 {
        let local = self.x87.next_value;
        self.x87.next_value = local.saturating_add(1);
        local
    }

    /// 今の制御語の RC (0 から 3) を積む。
    ///
    /// # 契約
    /// - 後: (cw >> 10) & 3 を積む命令を足す
    /// - 変える: self.code
    fn x87_push_rc(&mut self) {
        self.op(Instruction::LocalGet(self.x87.locals.cw));
        self.konst(10);
        self.op(Instruction::I32ShrU);
        self.konst(3);
        self.op(Instruction::I32And);
    }

    /// 今の制御語の RC (0 から 3) を新しい i32 の局所変数へ置く。
    ///
    /// # 契約
    /// - 後: (cw >> 10) & 3 を新しい i32 の局所変数へ置く命令を足し、その局所変数
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    fn x87_rc(&mut self) -> u32 {
        let local = self.x87.next_rc;
        self.x87.next_rc = local.saturating_add(1);
        self.x87_push_rc();
        self.op(Instruction::LocalSet(local));
        local
    }

    /// `track` の位置の ST(`i`) の値の f64 の局所変数。
    ///
    /// # 契約
    /// - 後: 周の中で書いた値の局所変数、書いていなければ欄の home
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&Self, &Track, u8) -> u32)]
    fn x87_st(&self, track: &Track, i: u8) -> u32 {
        let slot = track.slot(i);
        let home = self.x87.locals.home.get(slot).copied().unwrap_or(u32::MAX);
        track.value.get(slot).copied().flatten().unwrap_or(home)
    }

    /// 相手 `operand` の値の f64 の局所変数: レジスタは `track` の位置の ST(i)、メモリは読んだ値 `src` ([`Tier::x87_memory`])。
    ///
    /// # 契約
    /// - 後: レジスタは x87_st の局所変数、メモリは x87_memory の命令を足してその局所変数
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, &Track, Operand, [Value; 3], Option<Step>, u32) -> u32)]
    fn x87_operand(&mut self, track: &Track, operand: Operand, src: [Value; 3], before: Option<Step>, step: u32) -> u32 {
        match operand {
            Operand::St(i) => self.x87_st(track, i),
            Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => self.x87_memory(operand, src, before, step),
        }
    }

    /// 速い経路の条件 `mode` を、周の中で (最後の FLDCW の後に) 初めてなら確かめる。
    ///
    /// # 契約
    /// - 後: 初めてなら条件の局所変数が 0 のとき `before` で Interpret で抜ける命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Mode, Option<Step>, u32) -> ())]
    fn x87_mode(&mut self, mode: Mode, before: Option<Step>, step: u32) {
        let l = self.x87.locals;
        let (checked, local) = match mode {
            Mode::Arith => (&mut self.x87.arith_checked, l.arith_ok),
            Mode::Single => (&mut self.x87.single_checked, l.single_ok),
            Mode::Precise => (&mut self.x87.pe_checked, l.pe),
        };
        if *checked {
            return;
        }
        *checked = true;
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }

    /// x87 の命令 `lifted` (作用 `k`、計算 `x`)。
    ///
    /// # 契約
    /// - 前: 読む値 (x.src) と書く番地は計算してある @caller
    /// - 後: 速い経路の条件が成り立てば f64 で計算して翻訳の途中の状態を命令の後にし (メモリへ書く命令は書き、FCOMI の形と FNSTSW AX は値を作用の値にする)、成り立たなければ `before` で Interpret で抜ける。スタックの誤りなら必ず抜け、後の x87 の命令を作らない @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Lifted, X87Step, Option<Step>, u32, Step) -> ())]
    pub(in crate::tier) fn x87(&mut self, k: u32, lifted: Lifted, x: X87Step, before: Option<Step>, step: u32, after: Step) {
        if self.x87.track.dead {
            return;
        }
        self.x87_enter(before, step);
        let op = lifted.get();
        if lifted.wide() && !self.x87.plan.form.extended() {
            self.exit(before, step, Code::Interpret);
            self.x87.track.dead = true;
            return;
        }
        let old = self.x87.track;
        let mut next = old;
        let moves = lifted.moves();
        if !next.apply(moves, false, &mut Needs::default()) {
            self.exit(before, step, Code::Interpret);
            self.x87.track.dead = true;
            return;
        }
        if !op.control() {
            next.ip = Some(x.at);
        }
        match super::super::x87::sets_c1(op) {
            super::super::x87::SetsC1::Zero => next.c1 = C1::Zero,
            super::super::x87::SetsC1::Kept | super::super::x87::SetsC1::Rounded => {}
        }
        // 書いた値: 積んだ後の TOP からの ST(i)。
        let pushed = |i: u8| usize::from(old.off.wrapping_add(if moves.push { 7 } else { 0 }).wrapping_add(i) & 7);
        let put = |next: &mut Track, i: u8, value: u32| {
            if let Some(slot) = next.value.get_mut(pushed(i)) {
                *slot = Some(value);
            }
        };
        match op {
            X87::Load(src) => {
                let value = self.x87_operand(&old, src, x.src, before, step);
                put(&mut next, 0, value);
            }
            X87::Constant(which) if self.x87.plan.form.extended() => {
                let value = self.x87_extended_constant(which);
                put(&mut next, 0, value);
            }
            X87::Constant(which) => {
                let value = self.x87_fresh();
                self.op(Instruction::F64Const(if which == Constant::One { 1.0 } else { 0.0 }.into()));
                self.op(Instruction::LocalSet(value));
                put(&mut next, 0, value);
            }
            X87::Store { dst, pop: _, truncate } => {
                let value = self.x87_st(&old, 0);
                match dst {
                    Operand::St(i) => put(&mut next, i, value),
                    Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => {
                        let bytes = self.x87_stored(dst, truncate, value, &mut next, before, step);
                        // 80 ビットの値はそのまま書く (丸めないので、状態語へ入れる答えが無い)。
                        let computed = self.x87.plan.form.extended() && !matches!(bytes, Bytes::Ten(_));
                        self.unit_store(x.addr, bytes, before, step, after, |tier| {
                            if computed {
                                tier.x87_answered(C1_BIT);
                            }
                            tier.x87.track = next;
                        });
                        return;
                    }
                }
            }
            X87::StorePopQuiet(i) => {
                let value = self.x87_st(&old, 0);
                put(&mut next, i, value);
            }
            X87::ArithTo { op, dst, pop: _ } => {
                let (a, b) = (self.x87_st(&old, dst), self.x87_st(&old, 0));
                let value = self.x87_arith(op, a, b, &mut next, before, step);
                put(&mut next, dst, value);
            }
            X87::Arith { op, src } => {
                let a = self.x87_st(&old, 0);
                let b = self.x87_operand(&old, src, x.src, before, step);
                let value = self.x87_arith(op, a, b, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Compare { src, pops: _, unordered } => {
                let a = self.x87_st(&old, 0);
                let b = Some(self.x87_operand(&old, src, x.src, before, step));
                self.x87_condition(a, b, unordered, before, step);
            }
            X87::Test => {
                let a = self.x87_st(&old, 0);
                self.x87_condition(a, None, false, before, step);
            }
            X87::CompareFlags { src, pop: _, unordered } if self.x87.plan.form.extended() => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                self.x87_extended_compare(a, Some(b), unordered, before, step);
                // C0・C2・C3 は、状態語を 8 ビット下げると CF・PF・ZF の位置に来る。
                self.op(Instruction::LocalGet(self.x87.locals.tmp[0]));
                self.konst(STATUS_SHIFT.saturating_add(8));
                self.op(Instruction::I32ShrU);
                self.konst(u32::from(CONDITION >> 8));
                self.op(Instruction::I32And);
                self.yielded(k);
            }
            X87::CompareFlags { src, pop: _, unordered: _ } => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                // CF (小さい)、ZF (等しい)、大きいなら 0。
                self.konst(sake_cpu::Flags::CF);
                self.konst(sake_cpu::Flags::ZF);
                self.konst(0);
                self.x87_compare(a, Some(b), Instruction::F64Eq);
                self.op(Instruction::Select);
                self.x87_compare(a, Some(b), Instruction::F64Lt);
                self.op(Instruction::Select);
                self.yielded(k);
            }
            X87::Unary(unary) => {
                let a = self.x87_st(&old, 0);
                let value = self.x87_unary(unary, a, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Exchange(i) => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, i));
                put(&mut next, 0, b);
                put(&mut next, i, a);
            }
            X87::MoveIf { cond, src } => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                let value = self.x87_fresh();
                let l = self.x87.locals;
                let exponents = self.x87.plan.form.extended().then(|| (l.exponent(b), l.exponent(a), l.exponent(value)));
                for (b, a, value) in core::iter::once((b, a, value)).chain(exponents) {
                    self.op(Instruction::LocalGet(b));
                    self.op(Instruction::LocalGet(a));
                    self.x87_holds(cond, x.flags);
                    self.op(Instruction::Select);
                    self.op(Instruction::LocalSet(value));
                }
                put(&mut next, 0, value);
            }
            X87::StoreStatus(to) => {
                if !self.x87_status_word(&old, before, step) {
                    return;
                }
                match to {
                    StatusTo::Ax => self.yielded(k),
                    StatusTo::Mem(_) => return self.x87_store_word(x.addr, before, step, after, next),
                }
            }
            X87::StoreControl(_) => {
                self.op(Instruction::LocalGet(self.x87.locals.cw));
                return self.x87_store_word(x.addr, before, step, after, next);
            }
            X87::LoadControl(_) => self.x87_load_control(x.src, before, step),
            X87::Examine => {
                let a = self.x87_st(&old, 0);
                self.x87_float(Op::Examine, [Argument::Local(a), Argument::Zero], self.x87.locals.wide[0], before, step);
                self.x87_answered(CONDITIONS);
                Self::x87_known_c1(&mut next);
            }
            X87::Scale => {
                let value = self.x87_calculated((Op::Scale, true, C1_BIT), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Remainder { nearest } => {
                let op = if nearest { Op::RemainderNearest } else { Op::Remainder };
                let value = self.x87_calculated((op, true, CONDITIONS), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Math(which) => {
                // 二つの値を取る計算は ST(1) へ書いてから下ろす。
                let (op, to) = match which {
                    Math::Exp2Minus1 => (Op::Exp2Minus1, 0),
                    Math::Log2 => (Op::Log2, 1),
                    Math::Log2Plus1 => (Op::Log2Plus1, 1),
                    Math::Atan => (Op::Atan, 1),
                };
                let value = self.x87_calculated((op, to == 1, C1_BIT), &old, &mut next, before, step);
                put(&mut next, to, value);
            }
            X87::Trig(Function::Sin) => {
                let value = self.x87_calculated((Op::Sin, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Trig(Function::Cos) => {
                let value = self.x87_calculated((Op::Cos, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Trig(Function::Tan) => {
                let value = self.x87_calculated((Op::Tan, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 1, value);
                let one = self.x87_extended_constant(Constant::One);
                put(&mut next, 0, one);
            }
            X87::Trig(Function::SinCos) => {
                let a = self.x87_st(&old, 0);
                let l = self.x87.locals;
                let sin = self.x87_computed(Op::Sin, [Argument::Local(a), Argument::Zero], before, step);
                self.op(Instruction::LocalGet(l.tmp[0]));
                self.op(Instruction::LocalSet(l.tmp[1]));
                let cos = self.x87_computed(Op::Cos, [Argument::Local(a), Argument::Zero], before, step);
                // PE はどちらかの、C1 は余弦の答え。
                self.op(Instruction::LocalGet(l.tmp[1]));
                self.konst(u32::from(STATUS & EXCEPTIONS) << STATUS_SHIFT);
                self.op(Instruction::I32And);
                self.op(Instruction::LocalGet(l.tmp[0]));
                self.op(Instruction::I32Or);
                self.op(Instruction::LocalSet(l.tmp[0]));
                self.x87_answered(C1_BIT | C2);
                Self::x87_known_c1(&mut next);
                put(&mut next, 1, sin);
                put(&mut next, 0, cos);
            }
            X87::Extract => {
                let a = self.x87_st(&old, 0);
                let exponent = self.x87_computed(Op::Exponent, [Argument::Local(a), Argument::Zero], before, step);
                let significand = self.x87_computed(Op::Significand, [Argument::Local(a), Argument::Zero], before, step);
                put(&mut next, 1, exponent);
                put(&mut next, 0, significand);
            }
            X87::ClearExceptions => {
                let sw = self.x87.locals.sw;
                self.op(Instruction::LocalGet(sw));
                self.konst(!u32::from(EXCEPTIONS | STACK_FAULT));
                self.op(Instruction::I32And);
                self.op(Instruction::LocalSet(sw));
            }
            // 何もしない命令と、持ち上げない命令 (Lifted が包まない)。
            X87::Wait
            | X87::Nop
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::Legacy => {}
        }
        self.x87.track = next;
    }

    /// 80 ビットの形で `op` を ST(0) (`second` なら ST(1) も) に施した新しい値の組。命令が書く条件の符号は `changed`。
    ///
    /// # 契約
    /// - 後: 計算して、PE と `changed` のビットを状態語へ入れる命令を足し、`next` の C1 を状態語のビットにし、値の組を返す @test(wide_instructions_stay_in_the_module_at_every_precision_and_rounding)
    /// - 変える: self, next
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号と状態語のビットはどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, (Op, bool, u16), &Track, &mut Track, Option<Step>, u32) -> u32)]
    fn x87_calculated(&mut self, (op, second, changed): (Op, bool, u16), old: &Track, next: &mut Track, before: Option<Step>, step: u32) -> u32 {
        let a = self.x87_st(old, 0);
        let b = if second { Argument::Local(self.x87_st(old, 1)) } else { Argument::Zero };
        let value = self.x87_computed(op, [Argument::Local(a), b], before, step);
        self.x87_answered(changed);
        Self::x87_known_c1(next);
        value
    }

    /// 積んである i32 の下位 2 バイト (状態語か制御語) を番地 `addr` へ書く。
    ///
    /// # 契約
    /// - 後: unit_store と同じ (書いた後の翻訳の途中の状態は `next`)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Value, Option<Step>, u32, Step, Track) -> ())]
    fn x87_store_word(&mut self, addr: Value, before: Option<Step>, step: u32, after: Step, next: Track) {
        let word = self.x87.locals.tmp[1];
        self.op(Instruction::LocalSet(word));
        self.unit_store(addr, Bytes::Word(Width::W16, word), before, step, after, |tier| tier.x87.track = next);
    }

    /// メモリへ書く値 `bytes` を番地 `addr` へ書く。x87 か MMX の翻訳の途中の状態は、失敗の抜け道の後に
    /// `done` が命令の後にする。
    ///
    /// # 契約
    /// - 後: 速い経路の表で引いて書き、外れたら受け渡しの領域から import で書く命令を足す。失敗したら `before` で Fault、命令を書き換えたら `after` で Next で抜ける。翻訳の途中の状態は done で命令の後にする
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Value, Bytes, Option<Step>, u32, Step, F) -> ())]
    pub(super) fn unit_store<F: Fn(&mut Self)>(&mut self, addr: Value, bytes: Bytes, before: Option<Step>, step: u32, after: Step, done: F) {
        let (access, len) = match bytes {
            Bytes::Word(width, value) => (crate::fast::Access::Store(width, value), width.bytes()),
            Bytes::Quad(value) => (crate::fast::Access::StoreWide(Span::Eight, crate::fast::Wide::Halves([value, value])), 8),
            Bytes::Ten(value) => (crate::fast::Access::StoreTen { significand: value, exponent: self.x87.locals.exponent(value) }, 10),
        };
        crate::fast::open(&mut self.code, access, local(self.block, addr), self.entry, self.bases);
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
    /// - 変える: self, next.c1
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Operand, bool, u32, &mut Track, Option<Step>, u32) -> Bytes)]
    fn x87_stored(&mut self, dst: Operand, truncate: bool, value: u32, next: &mut Track, before: Option<Step>, step: u32) -> Bytes {
        if self.x87.plan.form.extended() {
            if matches!(dst, Operand::Real(_, Real::F80)) {
                return Bytes::Ten(value);
            }
            Self::x87_known_c1(next);
            return self.x87_extended_stored(dst, truncate, value, before, step);
        }
        let l = self.x87.locals;
        let (word, wide) = (l.tmp[1], l.wide[0]);
        match dst {
            Operand::Real(_, Real::F64) => {
                self.op(Instruction::LocalGet(value));
                self.op(Instruction::I64ReinterpretF64);
                self.op(Instruction::LocalSet(wide));
                Bytes::Quad(wide)
            }
            Operand::Real(_, Real::F32) => {
                self.x87_mode(Mode::Single, before, step);
                self.op(Instruction::LocalGet(value));
                self.op(Instruction::F32DemoteF64);
                self.op(Instruction::I32ReinterpretF32);
                self.op(Instruction::LocalTee(word));
                // 符号を除いて、最小の正規化数より大きく無限大より小さいか。
                self.konst(0x7FFF_FFFF);
                self.op(Instruction::I32And);
                self.konst(0x0080_0001);
                self.op(Instruction::I32Sub);
                self.konst(SINGLE_EXPONENT - 0x0080_0001);
                self.op(Instruction::I32LtU);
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
                let rc = if truncate { Second::Fixed(3) } else { Second::Rc(self.x87_rc()) };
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
                self.op(Instruction::LocalSet(wide));
                match integer {
                    Integer::I64 => Bytes::Quad(wide),
                    Integer::I16 | Integer::I32 => {
                        self.op(Instruction::LocalGet(wide));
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
    ///
    /// # 契約
    /// - 後: RC 0 は最も近い偶数、1 は下、2 は上、3 は 0 へ向けて丸めた値を real へ置く命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Second, u32) -> ())]
    fn x87_rounded(&mut self, value: u32, rc: Second, real: u32) {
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

