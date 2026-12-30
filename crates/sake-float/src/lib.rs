//! 互換層の DLL の計算の数: SSE の単精度 [`Single`] と倍精度 [`double::Double`]、x87 の登録の上の値 [`Wide`]。
//!
//! d3dx9_35 や x3daudio1_7 は関数ごとに SSE か x87 で計算し、x87 の途中の値はスレッドの制御語の精度 (Windows の既定は倍精度、
//! Direct3D 9 の装置を作った後は単精度) で丸める。答えの最後のビットは計算の順と丸めの回数で変わるので、二つを型で分け、
//! [`Wide`] から [`Single`] へは [`Wide::single`] だけが丸める。
//!
//! 演算が起こした例外の旗は、実機では MXCSR と x87 の状態語に残る。ここでは値が、自分を求めるまでに起きた旗
//! ([`Raised`]) を持って運び、答えの値の旗を合わせたものが残る旗になる。答えに入らない計算の旗は [`Single::after`] で
//! 答えに継ぐ。

//!
//! この crate は `sake` を引かない。環境 ([`Floats`]) は値で受けるので、計算はゲストを動かさずに試験できる。呼んだスレッドから環境を
//! 読み、旗を書き戻すのは [`Floats::of`] と [`Raised::settle`] で、呼んだスレッドの CPU は呼び出し側が渡す。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod double;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub mod x87;
mod single;
mod wide;
pub use self::single::Single;
pub use self::wide::Wide;

use sake_cpu::{Cpu, Operands};
use sake_cpu::sse::Mxcsr;
use core::cmp::Ordering;
use core::ops::{Add, Div, Mul, Neg, Sub};

use sake_cpu::alu::low32;
use sake_cpu::exec::x87::arith_loaded;
use sake_cpu::f80::{Exceptions, F80, Function, Precision, Rounded, Rounding, Trig};
use sake_cpu::ieee::{self, Mode, Size};
use sake_cpu::inst::sse::Float;
use sake_cpu::inst::x87::Arith;
use sake_cpu::sse;

/// 符号のビット。
const SIGN: u32 = 0x8000_0000;
/// 1。
pub const ONE: u32 = 0x3F80_0000;
/// 状態語の、積み重ねの誤りの旗 (SF)。
const STACK_FAULT: u16 = 0x40;

/// 一つの関数の中で、何番目に FSINCOS に渡す角か。範囲の外の角はどちらも、空の登録を一つずつ降ろす。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Angle {
    /// 一つ目か、一つだけの角。
    First,
    /// 二つ目の角。
    Second,
}

/// 計算が起こした例外の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Raised {
    /// SSE の演算が起こした例外 (MXCSR に残る)。
    sse: Exceptions,
    /// x87 の演算が起こした例外 (状態語に残る)。
    x87: Exceptions,
    /// 一つ目と二つ目の角の三角関数が答えを積まず、空の登録を読んで降ろしたか。
    popped: [bool; 2],
}

impl Raised {
    /// SSE の例外 `exceptions` だけ。
    ///
    /// # 契約
    /// - 後: SSE の旗が `exceptions` で、x87 の旗は無い @kani(float_raised_joins)
    #[must_use]
    pub const fn sse(exceptions: Exceptions) -> Raised {
        Raised { sse: exceptions, x87: Exceptions::NONE, popped: [false; 2] }
    }

    /// x87 の例外 `exceptions` だけ。
    ///
    /// # 契約
    /// - 後: x87 の旗が `exceptions` で、SSE の旗は無い @kani(float_raised_joins)
    #[must_use]
    pub const fn x87(exceptions: Exceptions) -> Raised {
        Raised { sse: Exceptions::NONE, x87: exceptions, popped: [false; 2] }
    }

    /// 二つの計算の旗を合わせたもの。
    ///
    /// # 契約
    /// - 後: どちらかに在る旗だけが在る @kani(float_raised_joins)
    #[must_use]
    pub const fn with(self, other: Raised) -> Raised {
        let ([first, second], [other_first, other_second]) = (self.popped, other.popped);
        Raised { sse: self.sse.with(other.sse), x87: self.x87.with(other.x87), popped: [first || other_first, second || other_second] }
    }

    /// 答えの値 `values` が運んできた旗を合わせたもの。
    ///
    /// # 契約
    /// - 後: 値のどれかに在る旗だけが在る @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub fn of(values: &[Single]) -> Raised {
        values.iter().fold(Raised::default(), |raised, value| raised.with(value.raised))
    }

    /// MXCSR に足す旗と、x87 の状態語に足すビット (積み重ねの誤りを含む)。
    ///
    /// # 契約
    /// - 後: SSE の旗と、x87 の例外に積み重ねの誤りを足した状態語のビット @kani(float_raised_joins)
    #[must_use]
    pub const fn registers(self) -> (Exceptions, u16) {
        (self.sse, self.x87.bits() | if self.popped() == 0 { 0 } else { STACK_FAULT })
    }

    /// 起きた例外の旗を CPU `cpu` の MXCSR と x87 の状態語に足す。
    ///
    /// # 契約
    /// - 後: 起きた例外の旗が立ち、立っていた旗はそのまま。空の登録を降ろした回数だけ、積み重ねの頭が進む @test(sake::guests dxmath::the_default_host_matches_windows)
    pub fn settle(self, cpu: &mut Cpu) {
        let (sse, x87) = self.registers();
        let mut mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
        mxcsr.raise_flags(sse);
        cpu.sse.set_mxcsr_bits(mxcsr.bits());
        cpu.fpu.set_status_bits(sake_cpu::Masked { mask: x87, value: x87 });
        for _ in 0..self.popped() {
            cpu.fpu.pop();
        }
    }

    /// 積んでいない答えを降ろした回数 (空の登録を読む命令も、積み重ねの頭を一つ進める)。
    ///
    /// # 契約
    /// - 後: 範囲の外だった角の数 @kani(float_raised_joins)
    #[must_use]
    pub const fn popped(self) -> u32 {
        match self.popped {
            [false, false] => 0,
            [true, false] | [false, true] => 1,
            [true, true] => 2,
        }
    }
}

/// スレッドの計算の環境: MXCSR の丸め方と、x87 の制御語の精度と丸め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floats {
    /// SSE の丸め方。
    mode: Mode,
    /// x87 の精度。
    precision: Precision,
    /// x87 の丸めの方向。
    rounding: Rounding,
}

impl Floats {
    /// SSE の丸め方 `mode` と x87 の制御語 `control` の環境。
    ///
    /// # 契約
    /// - 後: 精度と丸めは制御語の欄のもの @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(mode: Mode, control: u16) -> Floats {
        Floats { mode, precision: Precision::from_control(control), rounding: Rounding::from_control(control) }
    }

    /// CPU `cpu` の計算の環境 (MXCSR の丸め方と x87 の制御語)。
    ///
    /// # 契約
    /// - 拒む: どちらかの例外を隠していなければ `None`
    /// - 後: その丸め方と精度の、例外の起きていない環境 @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub fn of(cpu: &Cpu) -> Option<Floats> {
        let mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
        let every = Exceptions::from_bits(u16::MAX);
        let masked = mxcsr.masked() == every && Exceptions::from_bits(cpu.fpu.control()) == every;
        masked.then(|| Floats::new(mxcsr.mode(), cpu.fpu.control()))
    }

    /// 単精度のビット `bits` の値。
    ///
    /// # 契約
    /// - 後: ビットがそのままの、旗の無い値 @kani(float_signs)
    pub const fn single(self, bits: u32) -> Single {
        Single { bits, raised: Raised { sse: Exceptions::NONE, x87: Exceptions::NONE, popped: [false; 2] }, floats: self }
    }

    /// 単精度のビットの並び `words` の値。
    ///
    /// # 契約
    /// - 後: 同じ順の、旗の無い値 @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub fn singles<const N: usize>(self, words: [u32; N]) -> [Single; N] {
        words.map(|bits| self.single(bits))
    }

    /// 0。
    ///
    /// # 契約
    /// - 後: 正の 0 @kani(float_signs)
    pub const fn zero(self) -> Single {
        self.single(0)
    }

    /// 1。
    ///
    /// # 契約
    /// - 後: 1 @test(sake::guests dxmath::the_default_host_matches_windows)
    pub const fn one(self) -> Single {
        self.single(ONE)
    }

    /// 数 `value` の単精度 (符号のない整数から倍精度を通して丸める)。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    pub fn count(self, value: u32) -> Single {
        let counted = ieee::from_int(Size::Single, i64::from(value), self.mode);
        self.single(low32(counted.bits)).after(Raised::sse(counted.raised))
    }

    /// x87 の登録に置いた整数 `value` (FILD)。
    ///
    /// # 契約
    /// - 後: `value` ちょうどの、旗の無い値 @test(sake::guests dxnear::the_default_host_matches_windows)
    pub fn integer(self, value: u32) -> Wide {
        Wide { value: F80::from_i64(i64::from(value)), raised: Raised::default(), floats: self }
    }
}
