//! x87 の命令の作用。
//!
//! 例外はまず隠したときの振る舞い (Intel SDM の masked response) で計算する。命令が隠していない
//! 例外を起こしたときは、その振る舞いへ直し、例外を待たせる ([`unmasked`])。隠していない例外が待って
//! いる (ES) ところで待つ命令を始めると、命令の前の状態のまま [`Trap::FloatError`] (#MF) で止まる。

use core::cmp::Ordering;

pub(crate) mod env;
mod scale;
mod unmasked;

pub(super) use self::env::image;
pub(crate) use self::unmasked::memory;

use crate::f80::{Class, Exceptions, F80, Function, Integer, Precision, Rounded, Rounding, Trig};
use crate::fpu::{C0, C1, C2, C3, EXCEPTIONS, Fpu, STACK_FAULT};
use crate::inst::MemRef;
use crate::inst::x87::{Arith, Constant, MoveIf, Operand, PopCount, Real, StatusTo, Unary, X87};
use crate::state::{Flags, Reg, RegBits, RegRef, Width};

use super::{Bus, Ctx, Done, Exit, Store, address_of};
use crate::inst::Trap;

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
    /// # 契約
    /// - 後: 例外の並びに `raised` の例外を足す (C1 は変えない)
    /// - 変える: self.flags
    const fn add(&mut self, raised: Exceptions) {
        self.flags |= raised.bits();
    }

    /// メモリへ書く値が、丸めずに表せる非正規化数か (`denormal`) を見る。下位桁あふれは、隠していなければ不正確でなくても起きる
    /// (Intel SDM 8.5.5)。
    ///
    /// # 契約
    /// - 前: `exceptions` と `denormal` は、同じ変換の例外と、結果が 0 でない非正規化数か @caller
    /// - 後: 下位桁あふれを隠しておらず、不正確でない非正規化数なら、下位桁あふれを足す @test(x87_unmasked_exceptions_match_the_real_cpu)
    /// - 変える: self.flags
    const fn exact_tiny(&mut self, exceptions: Exceptions, denormal: bool) {
        if denormal && !exceptions.contains(Exceptions::PRECISION) && self.control & Exceptions::UNDERFLOW.bits() == 0 {
            self.add(Exceptions::UNDERFLOW);
        }
    }

    /// ST(i) を読む。空きなら下位桁あふれで `None`。
    ///
    /// # 契約
    /// - 拒む: ST(`i`) が空きなら `None` (下位桁あふれ: 無効な演算と SF を足し、C1 = 0)
    /// - 後: ST(`i`) の値。空きでなければ何も足さない
    /// - 変える: self.c1, self.flags
    fn st(&mut self, fpu: &Fpu, i: RegBits) -> Option<F80> {
        let value = fpu.st(i);
        if value.is_none() {
            self.flags |= STACK;
            self.c1 = Some(false);
        }
        value
    }

    /// 丸めた結果の例外と C1 を足し、値を返す。
    ///
    /// # 契約
    /// - 後: 丸めた結果の値。その例外を足し、C1 を切り上げたかにする。小さすぎる・大きすぎる結果で下位桁あふれ・上位桁あふれを隠していなければ、指数をずらした値と、その丸めの不正確・切り上げ (小さすぎれば厳密でも下位桁あふれ)
    /// - 変える: self.c1, self.flags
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

/// 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111)。
///
/// # 契約
/// - 後: 比べた結果の C3・C2・C0 (大きい 000、小さい 001、等しい 100、順序が無い 111) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: 状態語のフラグの並びはビットの位置で決まり、添字・長さには使わない
#[flux_rs::spec(fn(Option<Ordering>) -> u16)]
const fn condition(order: Option<Ordering>) -> u16 {
    match order {
        Some(Ordering::Greater) => 0,
        Some(Ordering::Less) => C0,
        Some(Ordering::Equal) => C3,
        None => C3 | C2 | C0,
    }
}

/// 定数の値 (指数、0 へ向けて丸めた仮数、最も近い値への丸めで切り上げるか)。x87 は定数を 66 ビットで
/// 持ち、制御語の丸めの方向で 64 ビットへ丸める (精度の制御は効かない。不正確は知らせない)。
///
/// # 契約
/// - 後: 定数 `constant` の (指数、0 へ向けて丸めた 64 ビットの仮数、最も近い値への丸めで切り上げるか) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: 指数と仮数は値のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(Constant) -> (u16, u64, bool))]
const fn constant(constant: Constant) -> (u16, u64, bool) {
    match constant {
        Constant::One => (0x3FFF, 1 << 63, false),
        Constant::Log2Ten => (0x4000, 0xD49A_784B_CD1B_8AFE, false),
        Constant::Log2E => (0x3FFF, 0xB8AA_3B29_5C17_F0BB, true),
        Constant::Pi => (0x4000, 0xC90F_DAA2_2168_C234, true),
        Constant::Log10Two => (0x3FFD, 0x9A20_9A84_FBCF_F798, true),
        Constant::Ln2 => (0x3FFE, 0xB172_17F7_D1CF_79AB, true),
        Constant::Zero => (0, 0, false),
    }
}

/// # 契約
/// - 後: 定数 `which` を方向 `rounding` で 64 ビットの仮数へ丸めた値 (精度の制御は効かない) @test(x87_instructions_match_the_real_cpu)
const fn constant_value(which: Constant, rounding: Rounding) -> F80 {
    let (sign_exponent, significand, nearest_up) = constant(which);
    let exact = matches!(which, Constant::One | Constant::Zero);
    let up = match rounding {
        Rounding::Nearest => nearest_up,
        Rounding::Up => !exact,
        Rounding::Down | Rounding::Zero => false,
    };
    F80 { significand: if up { significand.wrapping_add(1) } else { significand }, sign_exponent }
}

/// FXAM の C3・C2・C0。
///
/// # 契約
/// - 後: FXAM の C3・C2・C0 (空きは 101) @test(x87_instructions_match_the_real_cpu)
///
/// 篩型で絞らない: 状態語のフラグの並びはビットの位置で決まり、添字・長さには使わない
#[flux_rs::spec(fn(Option<Class>) -> u16)]
const fn examine(class: Option<Class>) -> u16 {
    match class {
        Some(Class::Unsupported) => 0,
        Some(Class::Quiet | Class::Signaling) => C0,
        Some(Class::Normal) => C2,
        Some(Class::Infinity) => C2 | C0,
        Some(Class::Zero) => C3,
        None => C3 | C0,
        Some(Class::Denormal) => C3 | C2,
    }
}

/// # 契約
/// - 後: 演算 `op` を `a` (ST(0) か行き先) と `b` に精度 `precision`・方向 `rounding` で施した丸めた結果。逆の形 (SubR・DivR) は向きを入れ替える @test(x87_instructions_match_the_real_cpu)
fn arith(op: Arith, a: F80, b: F80, precision: Precision, rounding: Rounding) -> Rounded {
    match op {
        Arith::Add => a.add(b, precision, rounding),
        Arith::Mul => a.mul(b, precision, rounding),
        Arith::Sub => a.sub(b, precision, rounding),
        Arith::SubR => b.sub(a, precision, rounding),
        Arith::Div => a.div(b, precision, rounding),
        Arith::DivR => b.div(a, precision, rounding),
    }
}

/// ST(0) の値 `a` と、読んだ相手 `b` (メモリの値なら変換で起きた例外が `exceptions`) の演算 `op` を、例外を隠したときの
/// 振る舞いで計算する。メモリの SNaN は静かにせずに演算へ渡す (二つの NaN の規則は、SNaN と静かな NaN を区別する)。
///
/// # 契約
/// - 後: 丸めた結果と、変換で起きた例外のうち演算に入るもの @test(x87_instructions_match_the_real_cpu)
#[must_use]
pub fn arith_loaded(op: Arith, a: F80, b: F80, exceptions: Exceptions, precision: Precision, rounding: Rounding) -> (Rounded, Exceptions) {
    let b = if exceptions.contains(Exceptions::INVALID) { F80 { significand: b.significand & !QUIET, ..b } } else { b };
    (arith(op, a, b, precision, rounding), operand_exceptions(exceptions, Some(op), a, b))
}

/// メモリの相手の変換で起きた例外のうち、演算 `op` (比べるなら `None`) に入るもの。どちらかが NaN か
/// 受け付けない形なら、演算は NaN の規則か無効な演算になり、非正規化数 (DE) は知らせない。0 で割るときも
/// 知らせない (どちらも実機で確かめた。80 ビットの値の非正規化数は [`F80`] の演算が同じ規則で扱う)。
///
/// # 契約
/// - 後: どちらかが NaN か受け付けない形か、0 で割るなら DE を除いた `exceptions`、それ以外は `exceptions` のまま @test(x87_instructions_match_the_real_cpu)
fn operand_exceptions(exceptions: Exceptions, op: Option<Arith>, a: F80, b: F80) -> Exceptions {
    let nan = |value: F80| value.is_nan() || value.class() == Class::Unsupported;
    let zero_divide = match op {
        Some(Arith::Div) => b.class() == Class::Zero,
        Some(Arith::DivR) => a.class() == Class::Zero,
        Some(Arith::Add | Arith::Mul | Arith::Sub | Arith::SubR) | None => false,
    };
    if nan(a) || nan(b) || zero_divide { without_denormal(exceptions) } else { exceptions }
}

/// DE を除いた例外。FST・FIST は非正規化数を知らせない (Intel SDM の例外の表に #D が無い。実機で
/// 確かめた)。
///
/// # 契約
/// - 後: `exceptions` から DE だけを除いた並び
const fn without_denormal(exceptions: Exceptions) -> Exceptions {
    Exceptions::from_bits(exceptions.bits() & !Exceptions::DENORMAL.bits())
}

/// 整数の幅のバイト数。
///
/// # 契約
/// - 後: 整数の幅 `integer` のバイト数 (2・4・8) @flux
#[flux_rs::spec(fn(Integer[@i]) -> usize[if i == Integer::I16 { 2 } else if i == Integer::I32 { 4 } else { 8 }])]
const fn int_bytes(integer: Integer) -> usize {
    match integer {
        Integer::I16 => 2,
        Integer::I32 => 4,
        Integer::I64 => 8,
    }
}

/// FCMOVcc の条件が成り立つか。
///
/// # 契約
/// - 後: FCMOVcc の条件 `cond` が EFLAGS `flags` の CF・ZF・PF で成り立つか @test(x87_instructions_match_the_real_cpu)
const fn holds(cond: MoveIf, flags: Flags) -> bool {
    let (cf, zf, pf) = (flags.any(Flags::CF), flags.any(Flags::ZF), flags.any(Flags::PF));
    match cond {
        MoveIf::Below => cf,
        MoveIf::Equal => zf,
        MoveIf::BelowEqual => cf || zf,
        MoveIf::Unordered => pf,
        MoveIf::NotBelow => !cf,
        MoveIf::NotEqual => !zf,
        MoveIf::NotBelowEqual => !cf && !zf,
        MoveIf::NotUnordered => !pf,
    }
}

impl<B: Bus> Ctx<'_, B> {
    /// この命令が書く x87 の状態 (初めて触れるときに、命令の前の状態から写す)。
    ///
    /// # 契約
    /// - 後: この命令が書く x87 の状態。初めて触れるときは命令の前の状態の写し
    /// - 変える: self.fpu
    fn fpu(&mut self) -> &mut Fpu {
        let old = self.old;
        self.fpu.get_or_insert(old.fpu)
    }

    /// # 契約
    /// - 拒む: 待つ命令で隠していない例外が待っていれば、その例外の `Trap::FloatError` (#MF)。メモリを読めなければ `Fault`
    /// - 後: x87 の命令 `op` を隠したときの振る舞いで計算し (隠していない例外を起こしたら、その振る舞いへ直し)、例外と C1 を状態語へ足し、書き込みを返す。制御の命令でなければ FIP を命令の番地にする @test(x87_instructions_match_the_real_cpu)
    /// - 変える: self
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
        fpu.set_status_bits(raised.flags, raised.flags);
        if let Some(c1) = raised.c1 {
            fpu.set_status_bits(C1, if c1 { C1 } else { 0 });
        }
        Ok(done)
    }

    /// 相手を読み、80 ビットの値にする。ST(i) が空きなら下位桁あふれ (`raised` に足す) で `None`。メモリの
    /// 値の変換で起きた例外 (SNaN の IE、非正規化数の DE) は返すだけで、足すのは呼び出し側。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: 相手 `src` の 80 ビットの値 (ST(i) が空きなら `None` で下位桁あふれを `raised` に足す) と、メモリの値の変換で起きた例外 (足すのは呼び出し側)
    /// - 変える: raised.c1, raised.flags, self.bus
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST(i) の下位桁あふれと Bus の失敗の理由。step は誤りのとき写しを捨てる
    fn load_operand(&mut self, src: Operand, raised: &mut Raised) -> Result<(Option<F80>, Exceptions), Exit> {
        let converted = |loaded: Rounded| (Some(loaded.value), loaded.raised);
        Ok(match src {
            Operand::St(i) => (raised.st(&self.old.fpu, i), Exceptions::NONE),
            Operand::Real(mem, Real::F32) => converted(F80::from_f32_bits(u32::from_le_bytes(self.load_array(address_of(self.old, mem))?))),
            Operand::Real(mem, Real::F64) => converted(F80::from_f64_bits(u64::from_le_bytes(self.load_array(address_of(self.old, mem))?))),
            Operand::Real(mem, Real::F80) => (Some(F80::from_bytes(self.load_array(address_of(self.old, mem))?)), Exceptions::NONE),
            Operand::Int(mem, integer) => {
                let addr = address_of(self.old, mem);
                let value = match integer {
                    Integer::I16 => i64::from(i16::from_le_bytes(self.load_array(addr)?)),
                    Integer::I32 => i64::from(i32::from_le_bytes(self.load_array(addr)?)),
                    Integer::I64 => i64::from_le_bytes(self.load_array(addr)?),
                };
                (Some(F80::from_i64(value)), Exceptions::NONE)
            }
            Operand::Bcd(mem) => (Some(F80::from_bcd(self.load_array(address_of(self.old, mem))?)), Exceptions::NONE),
        })
    }

    /// `value` を積む。積む先が空きでなければ上位桁あふれ (C1 = 1) で、不定値を積む。読む相手が空きだった
    /// (`value` が `None`、下位桁あふれ) なら、積む先によらず C1 = 0 で不定値を積む (実機で確かめた)。
    ///
    /// # 契約
    /// - 後: `value` を積む。積む先が空きでなければ上位桁あふれ (C1 = 1) で不定値、`value` が `None` なら C1 を変えずに不定値を積む @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    fn push_value(&mut self, value: Option<F80>, raised: &mut Raised) {
        let fpu = self.fpu();
        match value {
            Some(value) if fpu.room() => {
                fpu.push(value);
                raised.c1 = Some(false);
            }
            Some(_) => {
                fpu.push(F80::INDEFINITE);
                raised.flags |= STACK;
                raised.c1 = Some(true);
            }
            None => fpu.push(F80::INDEFINITE),
        }
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: 命令 `op` の作用を写しへ施し、起きた例外と C1 を `raised` に入れ、書き込みを返す @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.bus, self.fpu, self.next
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus, self.fpu, self.next — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる
    fn x87_op(&mut self, op: X87, raised: &mut Raised) -> Result<Done, Exit> {
        let control = self.old.fpu.control();
        let (precision, rounding) = (Precision::from_control(control), Rounding::from_control(control));
        Ok(match op {
            X87::Load(src) => self.load_st(src, raised)?,
            X87::Constant(which) => {
                self.push_value(Some(constant_value(which, rounding)), raised);
                Done::NOTHING
            }
            X87::Store { dst, pop, truncate } => {
                let value = raised.st(&self.old.fpu, 0).unwrap_or(F80::INDEFINITE);
                let store = self.store_value(dst, value, if truncate { Rounding::Zero } else { rounding }, raised);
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
            X87::Compare { src, pops, unordered } => self.compare_st(src, pops, unordered, raised)?,
            X87::CompareFlags { src, pop, unordered } => self.compare_flags(src, pop, unordered, raised),
            X87::Test => {
                let a = raised.st(&self.old.fpu, 0);
                let order = Self::compare(a, Some(F80::ZERO), true, raised);
                raised.c1 = Some(false);
                self.fpu().set_status_bits(C3 | C2 | C0, condition(order));
                Done::NOTHING
            }
            X87::Examine => {
                let fpu = self.fpu();
                let class = fpu.st(0).map(F80::class);
                let sign = if fpu.raw(0).negative() { C1 } else { 0 };
                fpu.set_status_bits(C3 | C2 | C1 | C0, examine(class) | sign);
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
                let (a, b) = (raised.st(fpu, 0).unwrap_or(F80::INDEFINITE), raised.st(fpu, i).unwrap_or(F80::INDEFINITE));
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
                self.fpu().set_status_bits(EXCEPTIONS | STACK_FAULT, 0);
                Done::NOTHING
            }
            X87::Wait | X87::Nop | X87::Legacy => Done::NOTHING,
        })
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FLD・FILD: `src` を読んで積む。上位桁あふれなら変換の例外は知らせない @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.bus, self.fpu
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST(i) の下位桁あふれと Bus の失敗の理由 (積む前に抜ける)
    fn load_st(&mut self, src: Operand, raised: &mut Raised) -> Result<Done, Exit> {
        let (value, exceptions) = self.load_operand(src, raised)?;
        // 上位桁あふれなら、変換の例外 (DE・SNaN の IE) は知らせない (実機で確かめた)。
        if self.old.fpu.room() {
            raised.add(exceptions);
        }
        self.push_value(value, raised);
        Ok(Done::NOTHING)
    }

    /// # 契約
    /// - 後: FCMOVcc: 条件が成り立てば ST(0) を ST(`src`) にする。どちらかが空きなら ST(0) を不定値にする @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    fn move_if(&mut self, cond: MoveIf, src: RegBits, raised: &mut Raised) -> Done {
        let fpu = &self.old.fpu;
        let (a, b) = (raised.st(fpu, 0), raised.st(fpu, src));
        match (a, b) {
            (Some(_), Some(b)) if holds(cond, self.old.flags) => self.fpu().set_st(0, b),
            (Some(_), Some(_)) => {}
            (None, _) | (_, None) => self.fpu().set_st(0, F80::INDEFINITE),
        }
        Done::NOTHING
    }

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: ST(0) と `src` の演算 `op` の結果を ST(0) へ入れる。どちらかが空きなら不定値。メモリの SNaN は静かにせずに渡す @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.bus, self.fpu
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

    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: FCOM・FUCOM の形: ST(0) と `src` を比べた C3・C2・C0 を状態語へ入れ、C1 = 0、`pops` 回下ろす @test(x87_instructions_match_the_real_cpu) @test(ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not)
    /// - 変える: raised.c1, raised.flags, self.bus, self.fpu
    /// - 失敗: 変えうる raised.c1, raised.flags, self.bus — 読む前の ST の下位桁あふれと Bus の失敗の理由 (状態語を書く前に抜ける)
    fn compare_st(&mut self, src: Operand, pops: PopCount, unordered: bool, raised: &mut Raised) -> Result<Done, Exit> {
        let a = raised.st(&self.old.fpu, 0);
        let (b, exceptions) = self.load_operand(src, raised)?;
        if let (Some(a), Some(b)) = (a, b) {
            raised.add(operand_exceptions(exceptions, None, a, b));
        }
        let order = Self::compare(a, b, !unordered, raised);
        raised.c1 = Some(false);
        self.fpu().set_status_bits(C3 | C2 | C0, condition(order));
        for _ in 0..pops {
            self.fpu().pop();
        }
        Ok(Done::NOTHING)
    }

    /// # 契約
    /// - 後: FCOMI・FUCOMI の形: ST(0) と ST(`src`) を比べた結果を ZF・PF・CF へ入れ (他の状態の旗は 0)、`pop` なら下ろす @test(x87_instructions_match_the_real_cpu) @test(ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not)
    /// - 変える: raised.c1, raised.flags, self.fpu, self.next
    fn compare_flags(&mut self, src: RegBits, pop: bool, unordered: bool, raised: &mut Raised) -> Done {
        let (a, b) = (raised.st(&self.old.fpu, 0), raised.st(&self.old.fpu, src));
        let order = Self::compare(a, b, !unordered, raised);
        let bits = match order {
            Some(Ordering::Greater) => 0,
            Some(Ordering::Less) => Flags::CF,
            Some(Ordering::Equal) => Flags::ZF,
            None => Flags::ZF | Flags::PF | Flags::CF,
        };
        self.next.flags = self.next.flags.with(Flags::STATUS, bits);
        if pop {
            self.fpu().pop();
        }
        Done::NOTHING
    }

    /// # 契約
    /// - 後: ST(0) に一つの相手の演算 (符号の反転・絶対値・平方根・整数への丸め) を施す。空きなら不定値 @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    fn unary(&mut self, unary: Unary, precision: Precision, rounding: Rounding, raised: &mut Raised) -> Done {
        let value = match raised.st(&self.old.fpu, 0) {
            None => F80::INDEFINITE,
            Some(value) => match unary {
                Unary::Negate => {
                    raised.c1 = Some(false);
                    value.neg()
                }
                Unary::Abs => {
                    raised.c1 = Some(false);
                    value.abs()
                }
                Unary::Sqrt => raised.rounded(value.sqrt(precision, rounding)),
                Unary::Round => raised.rounded(value.round_int(rounding)),
            },
        };
        self.fpu().set_st(0, value);
        Done::NOTHING
    }

    /// 三角関数。ST(0) が空きなら下位桁あふれで不定値 (FSINCOS・FPTAN はさらに不定値を積む)。
    ///
    /// # 契約
    /// - 後: |ST(0)| ≥ 2^63 なら C2 = 1 で何も変えない。他は C2 = 0 で、FSIN・FCOS は ST(0) を結果にし、FSINCOS は ST(0) を sin にして cos を、FPTAN は ST(0) を tan にして 1 を積む。FSINCOS・FPTAN で積む先が空きでなければ、計算せずに上位桁あふれで ST(0) と積む値を不定値にする (C2 = 0)。ST(0) が空きなら下位桁あふれで不定値 (C2 = 0) @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    fn trig(&mut self, function: Function, rounding: Rounding, raised: &mut Raised) -> Done {
        let pushes = matches!(function, Function::SinCos | Function::Tan);
        let Some(value) = raised.st(&self.old.fpu, 0) else {
            self.fpu().set_status_bits(C2, 0);
            self.fpu().set_st(0, F80::INDEFINITE);
            if pushes {
                self.push_value(None, raised);
            }
            return Done::NOTHING;
        };
        if pushes && !self.old.fpu.room() {
            // 積む先が空きでなければ計算せず、ST(0) も積む値も不定値 (実機で確かめた)。
            self.fpu().set_status_bits(C2, 0);
            self.fpu().set_st(0, F80::INDEFINITE);
            self.push_value(Some(F80::INDEFINITE), raised);
            return Done::NOTHING;
        }
        match value.trig(function, rounding) {
            Trig::OutOfRange => {
                raised.c1 = Some(false);
                self.fpu().set_status_bits(C2, C2);
            }
            Trig::Values(first, second) => {
                self.fpu().set_status_bits(C2, 0);
                // C1 は FPTAN なら tan の切り上げ、FSINCOS なら積む cos の切り上げ (checks/x86-oracle で測った)。
                let up = if function == Function::Tan { first.up } else { second.up };
                let first = raised.rounded(first);
                if pushes {
                    let second_value = second.value;
                    raised.add(second.raised);
                    self.fpu().set_st(0, first);
                    self.push_value(Some(second_value), raised);
                    // 積めたなら上の `up` が C1 になる (積めなければ上位桁あふれの C1 = 1)。
                    if raised.c1 == Some(false) {
                        raised.c1 = Some(up);
                    }
                } else {
                    self.fpu().set_st(0, first);
                }
            }
        }
        Done::NOTHING
    }

    /// 比べる。どちらかが空きなら、順序が無い (下位桁あふれは `raised` に足してある)。
    ///
    /// # 契約
    /// - 拒む: どちらかが空きなら `None` (順序が無い。下位桁あふれは足してある)
    /// - 後: `a` と `b` の順序。比べて起きた例外を足す (`signaling` なら静かな NaN でも無効な演算) @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.flags
    fn compare(a: Option<F80>, b: Option<F80>, signaling: bool, raised: &mut Raised) -> Option<Ordering> {
        let (a, b) = (a?, b?);
        let (order, exceptions) = a.compare(b, signaling);
        raised.add(exceptions);
        order
    }

    /// ST(0) の値 `value` を `dst` へ書く (レジスタなら `next` を変え、メモリなら書き込みを返す)。
    ///
    /// # 契約
    /// - 拒む: 相手がレジスタなら `None` (写しの ST(i) を書く)
    /// - 後: `value` を `dst` の形へ方向 `rounding` で変換したメモリへの書き込み。変換の例外 (DE を除く) と C1 を足す @test(x87_instructions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.fpu
    fn store_value(&mut self, dst: Operand, value: F80, rounding: Rounding, raised: &mut Raised) -> Option<Store> {
        let at = |mem: MemRef| address_of(self.old, mem);
        match dst {
            Operand::St(i) => {
                raised.c1.get_or_insert(false);
                self.fpu().set_st(i, value);
                None
            }
            Operand::Real(mem, Real::F32) => {
                let (bits, exceptions, up) = value.to_f32_bits(rounding);
                raised.add(without_denormal(exceptions));
                raised.exact_tiny(exceptions, bits & 0x7FFF_FFFF != 0 && bits & 0x7F80_0000 == 0);
                raised.c1 = Some(up && raised.flags & STACK_FAULT == 0);
                Some(Store::bytes(at(mem), &bits.to_le_bytes()))
            }
            Operand::Real(mem, Real::F64) => {
                let (bits, exceptions, up) = value.to_f64_bits(rounding);
                raised.add(without_denormal(exceptions));
                raised.exact_tiny(exceptions, bits << 1 != 0 && bits & 0x7FF0_0000_0000_0000 == 0);
                raised.c1 = Some(up && raised.flags & STACK_FAULT == 0);
                Some(Store::bytes(at(mem), &bits.to_le_bytes()))
            }
            Operand::Real(mem, Real::F80) => {
                raised.c1.get_or_insert(false);
                Some(Store::bytes(at(mem), &value.to_bytes()))
            }
            Operand::Bcd(mem) => {
                let (bytes, exceptions, up) = value.to_bcd(rounding);
                raised.add(without_denormal(exceptions));
                raised.c1 = Some(up && raised.flags & STACK_FAULT == 0);
                Some(Store::bytes(at(mem), &bytes))
            }
            Operand::Int(mem, integer) => {
                let (int, exceptions, up) = value.to_int(integer, rounding);
                raised.add(without_denormal(exceptions));
                raised.c1 = Some(up && raised.flags & STACK_FAULT == 0);
                let bytes = int.to_le_bytes();
                Some(Store::bytes(at(mem), bytes.get(..int_bytes(integer)).unwrap_or(&bytes)))
            }
        }
    }
}
