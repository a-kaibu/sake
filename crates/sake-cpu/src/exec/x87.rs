//! x87 の命令の作用。
//!
//! 例外はまず隠したときの振る舞い (Intel SDM の masked response) で計算する。命令が隠していない
//! 例外を起こしたときは、その振る舞いへ直し、例外を待たせる ([`unmasked`])。隠していない例外が待って
//! いる (ES) ところで待つ命令を始めると、命令の前の状態のまま [`Trap::FloatError`] (#MF) で止まる。

use sake_isa::{Fraction, QuietNan};
use crate::state::Masked;

pub(crate) mod env;
mod scale;
mod unmasked;

pub(super) use self::env::image;
pub(crate) use self::unmasked::memory;

use sake_num::{Absent, OrAbsent as _};

use crate::f80::{Exceptions, F80, Precision, Rounded, Rounding};
use crate::fpu::{C0, C1, C2, C3, CONDITIONS, EXCEPTIONS, Fpu, STACK_FAULT, condition, examine};
use crate::inst::x87::{Arith, Operand, StatusTo, X87};
use crate::state::{Reg, RegBits, RegRef, Width};

use super::{Bus, Ctx, Done, Exit, Store, address_of};
use crate::inst::Trap;

mod memory;
mod values;
use self::values::{arith, holds};
pub use self::values::{arith_loaded};

mod compare;
mod functions;

/// スタックの誤り (空きのレジスタを読んだ、空きでないところへ積んだ): 無効な演算と SF。
const STACK: u16 = 0x01 | STACK_FAULT;

/// 静かな NaN の印 (仮数のビット 62)。
const QUIET: u64 = 1 << 62;


/// 一つの命令の計算: 起きた例外 (状態語の並び、SF を含む) と、C1 の値。
#[derive(Clone, Copy)]
struct Raised {
    flags: u16,
    c1: Option<bool>,
    /// 命令の前の制御語 (隠していない上位桁あふれ・下位桁あふれで、ずらした値を書くかを決める)。
    control: u16,
}

impl Raised {
    /// 例外の並びに `raised` の例外を足す (C1 は変えない)。
    const fn add(&mut self, raised: Exceptions) {
        self.flags |= raised.bits();
    }

    /// ST(i) を読む。空きなら下位桁あふれで `None`。
    fn st(&mut self, fpu: &Fpu, i: RegBits) -> Option<F80> {
        let value = fpu.st(i);
        if value.is_none() {
            self.flags |= STACK;
            self.c1 = Some(false);
        }
        value
    }

    /// メモリへ書く変換の例外 (非正規化数は知らせない) と C1 を足す。
    ///
    /// # 契約
    /// - 後: `exceptions` から DE を除いて足し、C1 を切り上げたか `up` (空きの値を書くなら 0) にする @test(x87_instructions_match_the_real_cpu)
    const fn stored(&mut self, exceptions: Exceptions, up: bool) {
        self.add(exceptions.without_denormal());
        self.c1 = Some(up && self.flags & STACK_FAULT == 0);
    }

    /// 丸めた結果の例外と C1 を足し、値を返す。
    fn rounded(&mut self, rounded: Rounded) -> F80 {
        if let Some(wrapped) = unmasked::wrapped(rounded, self.control) {
            self.add(wrapped.raised);
            self.c1 = Some(wrapped.up);
            return wrapped.value;
        }
        self.add(rounded.raised);
        self.c1 = Some(rounded.up);
        rounded.value
    }
}

impl<B: Bus> Ctx<'_, B> {
    /// この命令が書く x87 の状態 (初めて触れるときに、命令の前の状態から写す)。
    fn fpu(&mut self) -> &mut Fpu {
        let old = self.old;
        self.fpu.get_or_insert(old.fpu)
    }

    /// # 契約
    /// - 拒む: 待つ命令で隠していない例外が待っていれば、その例外の `Trap::FloatError` (#MF)。メモリを読めなければ `Fault`
    /// - 後: x87 の命令 `op` を隠したときの振る舞いで計算し (隠していない例外を起こしたら、その振る舞いへ直し)、例外と C1 を状態語へ足し、書き込みを返す。制御の命令でなければ FIP を命令の番地にする @test(x87_instructions_match_the_real_cpu)
    /// - 失敗: 変えうる self — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる
    #[inline(never)]
    pub(super) fn x87(&mut self, op: X87) -> Result<Done, Exit> {
        let old = self.old.fpu;
        if op.waits() && old.pending() {
            return Err(Exit::Trap(Trap::FloatError(old.pending_error())));
        }
        if !op.control() {
            self.fpu().last_ip = self.old.eip;
        }
        let mut raised = Raised { flags: 0, c1: None, control: old.control() };
        let done = self.x87_op(op, &mut raised)?;
        let done = if raised.flags & !old.control() & EXCEPTIONS == 0 { done } else { self.unmasked(op, &mut raised, done) };
        let fpu = self.fpu();
        fpu.set_status_bits(Masked { mask: raised.flags, value: raised.flags });
        if let Some(c1) = raised.c1 {
            fpu.set_status_bits(Masked { mask: C1, value: if c1 { C1 } else { 0 } });
        }
        Ok(done)
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: 命令 `op` の作用を写しへ施し、起きた例外と C1 を `raised` に入れ、書き込みを返す @test(x87_instructions_match_the_real_cpu)
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus, self.fpu, self.next — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる
    fn x87_op(&mut self, op: X87, raised: &mut Raised) -> Result<Done, Exit> {
        let control = self.old.fpu.control();
        let (precision, rounding) = (Precision::from_control(control), Rounding::from_control(control));
        Ok(match op {
            X87::Load(src) => self.load_st(src, raised)?,
            X87::Constant(which) => {
                self.push_value(Some(which.value(rounding)), raised);
                Done::NOTHING
            }
            X87::Store { dst, pop, fraction } => {
                let value = raised.st(&self.old.fpu, 0).absent(Absent::Empty, F80::INDEFINITE);
                let store = self.store_value(dst, value, if fraction == Fraction::Cut { Rounding::Zero } else { rounding }, raised);
                if pop {
                    self.fpu().pop();
                }
                Done::store(store)
            }
            X87::StorePopQuiet(i) => {
                if let Some(value) = self.old.fpu.st(0) {
                    self.fpu().set_st(i, value);
                }
                raised.c1 = Some(false);
                self.fpu().pop();
                Done::NOTHING
            }
            X87::Arith { op, src } => self.arith(op, src, precision, rounding, raised)?,
            X87::ArithTo { op, dst, pop } => {
                let (a, b) = (raised.st(&self.old.fpu, dst), raised.st(&self.old.fpu, 0));
                let value = match (a, b) {
                    (Some(a), Some(b)) => raised.rounded(arith(op, a, b, precision, rounding)),
                    (None, _) | (_, None) => F80::INDEFINITE,
                };
                self.fpu().set_st(dst, value);
                if pop {
                    self.fpu().pop();
                }
                Done::NOTHING
            }
            X87::Compare { src, pops, quiet } => self.compare_st(src, pops, quiet, raised)?,
            X87::CompareFlags { src, pop, quiet } => self.compare_flags(src, pop, quiet, raised),
            X87::Test => {
                let a = raised.st(&self.old.fpu, 0);
                let order = Self::compare(a, Some(F80::ZERO), QuietNan::Raises, raised);
                raised.c1 = Some(false);
                self.fpu().set_status_bits(Masked { mask: C3 | C2 | C0, value: condition(order) });
                Done::NOTHING
            }
            X87::Examine => {
                let fpu = self.fpu();
                let shown = examine(fpu.st(0).map(F80::class), fpu.raw(0).negative());
                fpu.set_status_bits(Masked { mask: CONDITIONS, value: shown });
                Done::NOTHING
            }
            X87::Unary(unary) => self.unary(unary, precision, rounding, raised),
            X87::Trig(function) => self.trig(function, rounding, raised),
            X87::Math(math) => self.math(math, rounding, raised),
            X87::Scale => self.scale(rounding, raised),
            X87::Extract => self.extract(raised),
            X87::Remainder { nearest } => self.remainder(nearest, raised),
            X87::Exchange(i) => {
                let fpu = &self.old.fpu;
                let (a, b) = (raised.st(fpu, 0).absent(Absent::Empty, F80::INDEFINITE), raised.st(fpu, i).absent(Absent::Empty, F80::INDEFINITE));
                raised.c1 = Some(false);
                self.fpu().set_st(0, b);
                self.fpu().set_st(i, a);
                Done::NOTHING
            }
            X87::Free { reg, pop } => {
                self.fpu().free(reg);
                raised.c1 = Some(false);
                if pop {
                    self.fpu().pop();
                }
                Done::NOTHING
            }
            X87::IncrementTop | X87::DecrementTop => {
                self.fpu().rotate(if op == X87::IncrementTop { 1 } else { 7 });
                raised.c1 = Some(false);
                Done::NOTHING
            }
            X87::MoveIf { cond, src } => self.move_if(cond, src, raised),
            X87::StoreStatus(StatusTo::Ax) => {
                self.next.set_part(RegRef::low(Width::W16, Reg::Eax), u32::from(self.old.fpu.status()));
                Done::NOTHING
            }
            X87::StoreStatus(StatusTo::Mem(mem)) => Done::store(Some(Store::value(address_of(self.old, mem), Width::W16, u32::from(self.old.fpu.status())))),
            X87::StoreControl(mem) => Done::store(Some(Store::value(address_of(self.old, mem), Width::W16, u32::from(control)))),
            X87::LoadControl(mem) => {
                let value = u16::from_le_bytes(self.load_array(address_of(self.old, mem))?);
                self.fpu().set_control(value);
                Done::NOTHING
            }
            X87::StoreEnv(mem, layout) => self.store_env(mem, layout),
            X87::LoadEnv(mem, layout) => self.load_env(mem, layout)?,
            X87::Save(mem, layout) => self.save(mem, layout),
            X87::Restore(mem, layout) => self.restore(mem, layout)?,
            X87::Init => {
                self.fpu().init();
                Done::NOTHING
            }
            X87::ClearExceptions => {
                self.fpu().set_status_bits(Masked { mask: EXCEPTIONS | STACK_FAULT, value: 0 });
                Done::NOTHING
            }
            X87::Wait | X87::Nop | X87::Legacy => Done::NOTHING,
        })
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: ST(0) と `src` の演算 `op` の結果を ST(0) へ入れる。どちらかが空きなら不定値。メモリの SNaN は静かにせずに渡す @test(x87_instructions_match_the_real_cpu)
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST の下位桁あふれと Bus の失敗の理由 (ST(0) を書く前に抜ける)
    fn arith(&mut self, op: Arith, src: Operand, precision: Precision, rounding: Rounding, raised: &mut Raised) -> Result<Done, Exit> {
        let a = raised.st(&self.old.fpu, 0);
        let (b, exceptions) = self.load_operand(src, raised)?;
        let value = match (a, b) {
            (Some(a), Some(b)) => {
                let (result, loaded) = arith_loaded(op, a, b, exceptions, precision, rounding);
                raised.add(loaded);
                raised.rounded(result)
            }
            (None, _) | (_, None) => F80::INDEFINITE,
        };
        self.fpu().set_st(0, value);
        Ok(Done::NOTHING)
    }
}
