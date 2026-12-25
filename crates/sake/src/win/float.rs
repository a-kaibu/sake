//! 互換層の DLL の計算の数: SSE の単精度 [`Single`] と倍精度 [`double::Double`]、x87 の登録の上の値 [`Wide`]。
//!
//! d3dx9_35 や x3daudio1_7 は関数ごとに SSE か x87 で計算し、x87 の途中の値はスレッドの制御語の精度 (Windows の既定は倍精度、
//! Direct3D 9 の装置を作った後は単精度) で丸める。答えの最後のビットは計算の順と丸めの回数で変わるので、二つを型で分け、
//! [`Wide`] から [`Single`] へは [`Wide::single`] だけが丸める。
//!
//! 演算が起こした例外の旗は、実機では MXCSR と x87 の状態語に残る。ここでは値が、自分を求めるまでに起きた旗
//! ([`Raised`]) を持って運び、答えの値の旗を合わせたものが残る旗になる。答えに入らない計算の旗は [`Single::after`] で
//! 答えに継ぐ。

pub(in crate::win) mod double;
pub(in crate::win) mod thread;
pub(in crate::win) mod x87;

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
pub(in crate::win) const ONE: u32 = 0x3F80_0000;
/// 状態語の、積み重ねの誤りの旗 (SF)。
const STACK_FAULT: u16 = 0x40;

/// 一つの関数の中で、何番目に FSINCOS に渡す角か。範囲の外の角はどちらも、空の登録を一つずつ降ろす。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Angle {
    /// 一つ目か、一つだけの角。
    First,
    /// 二つ目の角。
    Second,
}

/// 計算が起こした例外の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct Raised {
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
    /// - 後: SSE の旗が `exceptions` で、x87 の旗は無い @kani(d3dx_raised_joins)
    ///
    /// 篩型で絞らない: 旗はどの組でも (載せるだけ)
    #[flux_rs::spec(fn(Exceptions) -> Raised)]
    pub(in crate::win) const fn sse(exceptions: Exceptions) -> Raised {
        Raised { sse: exceptions, x87: Exceptions::NONE, popped: [false; 2] }
    }

    /// x87 の例外 `exceptions` だけ。
    ///
    /// # 契約
    /// - 後: x87 の旗が `exceptions` で、SSE の旗は無い @kani(d3dx_raised_joins)
    ///
    /// 篩型で絞らない: 旗はどの組でも (載せるだけ)
    #[flux_rs::spec(fn(Exceptions) -> Raised)]
    pub(in crate::win) const fn x87(exceptions: Exceptions) -> Raised {
        Raised { sse: Exceptions::NONE, x87: exceptions, popped: [false; 2] }
    }

    /// 二つの計算の旗を合わせたもの。
    ///
    /// # 契約
    /// - 後: どちらかに在る旗だけが在る @kani(d3dx_raised_joins)
    ///
    /// 篩型で絞らない: 旗はどの組でも (合わせるだけ)
    #[flux_rs::spec(fn(Raised, Raised) -> Raised)]
    pub(in crate::win) const fn with(self, other: Raised) -> Raised {
        let ([first, second], [other_first, other_second]) = (self.popped, other.popped);
        Raised { sse: self.sse.with(other.sse), x87: self.x87.with(other.x87), popped: [first || other_first, second || other_second] }
    }

    /// 答えの値 `values` が運んできた旗を合わせたもの。
    ///
    /// # 契約
    /// - 後: 値のどれかに在る旗だけが在る @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (合わせるだけ)
    #[flux_rs::spec(fn(&[Single]) -> Raised)]
    pub(in crate::win) fn of(values: &[Single]) -> Raised {
        values.iter().fold(Raised::default(), |raised, value| raised.with(value.raised))
    }

    /// MXCSR に足す旗と、x87 の状態語に足すビット (積み重ねの誤りを含む)。
    ///
    /// # 契約
    /// - 後: SSE の旗と、x87 の例外に積み重ねの誤りを足した状態語のビット @kani(d3dx_raised_joins)
    ///
    /// 篩型で絞らない: 旗はどの組でも (並べるだけ)
    #[flux_rs::spec(fn(Raised) -> (Exceptions, u16))]
    pub(in crate::win) const fn registers(self) -> (Exceptions, u16) {
        (self.sse, self.x87.bits() | if self.popped() == 0 { 0 } else { STACK_FAULT })
    }

    /// 積んでいない答えを降ろした回数 (空の登録を読む命令も、積み重ねの頭を一つ進める)。
    ///
    /// # 契約
    /// - 後: 範囲の外だった角の数 @kani(d3dx_raised_joins)
    ///
    /// 篩型で絞らない: 整数を受け取らない (返す数は 0 から 2)
    #[flux_rs::spec(fn(Raised) -> u32)]
    pub(in crate::win) const fn popped(self) -> u32 {
        match self.popped {
            [false, false] => 0,
            [true, false] | [false, true] => 1,
            [true, true] => 2,
        }
    }
}

/// スレッドの計算の環境: MXCSR の丸め方と、x87 の制御語の精度と丸め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Floats {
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
    ///
    /// 篩型で絞らない: 制御語はどの値でも (欄を読むだけ)
    #[flux_rs::spec(fn(Mode, u16) -> Floats)]
    pub(in crate::win) const fn new(mode: Mode, control: u16) -> Floats {
        Floats { mode, precision: Precision::from_control(control), rounding: Rounding::from_control(control) }
    }

    /// 単精度のビット `bits` の値。
    ///
    /// # 契約
    /// - 後: ビットがそのままの、旗の無い値 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Floats, u32) -> Single)]
    pub(in crate::win) const fn single(self, bits: u32) -> Single {
        Single { bits, raised: Raised { sse: Exceptions::NONE, x87: Exceptions::NONE, popped: [false; 2] }, floats: self }
    }

    /// 単精度のビットの並び `words` の値。
    ///
    /// # 契約
    /// - 後: 同じ順の、旗の無い値 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Floats, [u32; N]) -> [Single; N])]
    pub(in crate::win) fn singles<const N: usize>(self, words: [u32; N]) -> [Single; N] {
        words.map(|bits| self.single(bits))
    }

    /// 0。
    ///
    /// # 契約
    /// - 後: 正の 0 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Floats) -> Single)]
    pub(in crate::win) const fn zero(self) -> Single {
        self.single(0)
    }

    /// 1。
    ///
    /// # 契約
    /// - 後: 1 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Floats) -> Single)]
    pub(in crate::win) const fn one(self) -> Single {
        self.single(ONE)
    }

    /// 数 `value` の単精度 (符号のない整数から倍精度を通して丸める)。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数はどの値でも (丸めるだけ)
    #[flux_rs::spec(fn(Floats, u32) -> Single)]
    pub(in crate::win) fn count(self, value: u32) -> Single {
        let counted = ieee::from_int(Size::Single, i64::from(value), self.mode);
        self.single(low32(counted.bits)).after(Raised::sse(counted.raised))
    }

    /// x87 の登録に置いた整数 `value` (FILD)。
    ///
    /// # 契約
    /// - 後: `value` ちょうどの、旗の無い値 @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数はどの値でも (登録の値に全て収まる)
    #[flux_rs::spec(fn(Floats, u32) -> Wide)]
    pub(in crate::win) fn integer(self, value: u32) -> Wide {
        Wide { value: F80::from_i64(i64::from(value)), raised: Raised::default(), floats: self }
    }
}

/// 単精度の値。計算は SSE の命令と同じ規則で、演算ごとに単精度へ丸める。
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(in crate::win) struct Single {
    /// IEEE の単精度のビット。
    bits: u32,
    /// この値を求めるまでに起きた旗。
    raised: Raised,
    /// 計算の環境。
    floats: Floats,
}

impl Single {
    /// 値のビット。
    ///
    /// # 契約
    /// - 後: IEEE の単精度のビット @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (読むだけ)
    #[flux_rs::spec(fn(Single) -> u32)]
    pub(in crate::win) const fn bits(self) -> u32 {
        self.bits
    }

    /// 同じ環境の、ビット `bits` の定数。
    ///
    /// # 契約
    /// - 後: ビットが `bits` の、旗の無い値 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Single, u32) -> Single)]
    pub(in crate::win) const fn like(self, bits: u32) -> Single {
        self.floats.single(bits)
    }

    /// 旗 `raised` の起きた後の、同じ値。
    ///
    /// # 契約
    /// - 後: ビットは同じで、旗に `raised` を足した値 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: 旗はどの組でも (合わせるだけ)
    #[flux_rs::spec(fn(Single, Raised) -> Single)]
    pub(in crate::win) const fn after(self, raised: Raised) -> Single {
        Single { raised: self.raised.with(raised), ..self }
    }

    /// 命令 `op` の結果。
    ///
    /// # 契約
    /// - 後: 単精度へ丸めた結果で、二つの値の旗と演算の旗を持つ @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Single, Float, Single) -> Single)]
    fn apply(self, op: Float, other: Single) -> Single {
        let result = sse::float(op, Size::Single, u64::from(self.bits), u64::from(other.bits), self.floats.mode);
        self.like(low32(result.bits)).after(self.raised.with(other.raised).with(Raised::sse(result.raised)))
    }

    /// 逆数の近似 (RCPSS)。
    ///
    /// # 契約
    /// - 後: CPU の近似の値。例外は起こさない @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(in crate::win) fn reciprocal(self) -> Single {
        Single { bits: ieee::reciprocal(self.bits), ..self }
    }

    /// 平方根の逆数の近似 (RSQRTSS)。
    ///
    /// # 契約
    /// - 後: CPU の近似の値。例外は起こさない @test(sake::guests dxnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(in crate::win) fn reciprocal_root(self) -> Single {
        Single { bits: ieee::reciprocal_root(self.bits), ..self }
    }

    /// x87 の登録に読んだ値 (FLD m32)。
    ///
    /// # 契約
    /// - 後: 同じ値。SNaN は静かになり、非正規化数と SNaN の例外が旗に残る @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (登録の値に全て収まる)
    #[flux_rs::spec(fn(Single) -> Wide)]
    pub(in crate::win) fn wide(self) -> Wide {
        let loaded = F80::from_f32_bits(self.bits);
        Wide::kept(loaded, self.raised, self.floats)
    }

    /// x87 の登録を通して写した値 (FLD m32 と FSTP m32)。
    ///
    /// # 契約
    /// - 後: 同じ値。SNaN は静かになる @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(in crate::win) fn copied(self) -> Single {
        self.wide().single()
    }

    /// `other` との大小 (NaN なら `None`) と、比べるまでに起きた旗 (COMISS)。
    ///
    /// # 契約
    /// - 後: 大小と、二つの値の旗に比較の旗を足したもの @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN は比べられない)
    #[flux_rs::spec(fn(Single, Single) -> (Option<Ordering>, Raised))]
    pub(in crate::win) fn order(self, other: Single) -> (Option<Ordering>, Raised) {
        let (order, raised) = ieee::compare(Size::Single, u64::from(self.bits), u64::from(other.bits), true, self.floats.mode.daz);
        (order, self.raised.with(other.raised).with(Raised::sse(raised)))
    }

    /// `other` との大きい方 (MAXSS)。等しいか NaN なら `other`。
    ///
    /// # 契約
    /// - 後: `self` の方が大きいときだけ `self` で、二つの値の旗に比較の旗を足した値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN なら `other`)
    #[flux_rs::spec(fn(Single, Single) -> Single)]
    pub(in crate::win) fn max(self, other: Single) -> Single {
        self.apply(Float::Max, other)
    }

    /// 0 か (符号は問わない。NaN は 0 でない) と、比べるまでに起きた旗。x87 で比べる (FLD m32 と FCOMP)。
    ///
    /// # 契約
    /// - 後: 0 と等しいかと、値の旗に読み込みと比較の旗を足したもの @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN は比べられない)
    #[flux_rs::spec(fn(Single) -> (bool, Raised))]
    pub(in crate::win) fn is_zero(self) -> (bool, Raised) {
        let (loaded, zero) = (self.wide(), self.floats.integer(0));
        let (order, raised) = loaded.value.compare(zero.value, true);
        (order == Some(Ordering::Equal), loaded.raised.with(Raised::x87(raised)))
    }

    /// 符号を除いた値 (符号のビットを消す)。
    ///
    /// # 契約
    /// - 後: 符号のビットだけを消した値 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN も符号だけを消す)
    #[flux_rs::spec(fn(Single) -> Single)]
    pub(in crate::win) const fn abs(self) -> Single {
        Single { bits: self.bits & !SIGN, ..self }
    }

    /// `negative` なら符号を変えた値。
    ///
    /// # 契約
    /// - 後: `negative` なら符号のビットだけを変えた値、でなければ同じ値 @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN も符号だけを変える)
    #[flux_rs::spec(fn(Single, bool) -> Single)]
    pub(in crate::win) const fn negated_if(self, negative: bool) -> Single {
        if negative { Single { bits: self.bits ^ SIGN, ..self } } else { self }
    }

    /// 符号のビットが立っているか。
    ///
    /// # 契約
    /// - 後: 符号のビット @kani(d3dx_signs)
    ///
    /// 篩型で絞らない: ビットはどの値でも (読むだけ)
    #[flux_rs::spec(fn(Single) -> bool)]
    pub(in crate::win) const fn negative(self) -> bool {
        self.bits & SIGN != 0
    }
}

/// [`Single`] の二項演算。
macro_rules! single_operator {
    ($trait:ident $method:ident $op:ident) => {
        impl $trait for Single {
            type Output = Single;
            fn $method(self, other: Single) -> Single {
                self.apply(Float::$op, other)
            }
        }
    };
}
single_operator!(Add add Add);
single_operator!(Sub sub Sub);
single_operator!(Mul mul Mul);
single_operator!(Div div Div);

impl Neg for Single {
    type Output = Single;
    fn neg(self) -> Single {
        self.negated_if(true)
    }
}

/// x87 の登録の値。演算ごとに制御語の精度へ丸め、指数の範囲は 80 ビットのまま。
#[derive(Clone, Copy, Debug)]
#[must_use]
pub(in crate::win) struct Wide {
    /// 登録の値。
    value: F80,
    /// この値を求めるまでに起きた旗。
    raised: Raised,
    /// 計算の環境。
    floats: Floats,
}

impl Wide {
    /// 演算の結果 `result` の、それまでの旗が `raised` の値。
    ///
    /// # 契約
    /// - 後: 結果の値で、`raised` に演算の旗を足した旗を持つ @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 結果はどの値でも (載せるだけ)
    #[flux_rs::spec(fn(Rounded, Raised, Floats) -> Wide)]
    const fn kept(result: Rounded, raised: Raised, floats: Floats) -> Wide {
        Wide { value: result.value, raised: raised.with(Raised::x87(result.raised)), floats }
    }

    /// 登録の値と、メモリの単精度 `other` の演算 `op` (FADD m32 など)。
    ///
    /// # 契約
    /// - 後: 制御語の精度へ丸めた結果。SNaN を静かにせずに NaN を選ぶ @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ビットはどの値でも (NaN も規則どおりに計算する)
    #[flux_rs::spec(fn(Wide, Arith, Single) -> Wide)]
    fn with_memory(self, op: Arith, other: Single) -> Wide {
        let floats = self.floats;
        let loaded = F80::from_f32_bits(other.bits);
        let (result, raised) = arith_loaded(op, self.value, loaded.value, loaded.raised, floats.precision, floats.rounding);
        Wide::kept(result, self.raised.with(other.raised).with(Raised::x87(raised)), floats)
    }

    /// 単精度へ丸めた値 (FSTP m32)。
    ///
    /// # 契約
    /// - 後: 制御語の丸めの方向で単精度へ丸めた値 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (収まらなければ無限大か 0 へ丸まる)
    #[flux_rs::spec(fn(Wide) -> Single)]
    pub(in crate::win) fn single(self) -> Single {
        let (bits, raised, _) = self.value.to_f32_bits(self.floats.rounding);
        self.floats.single(bits).after(self.raised.with(Raised::x87(raised)))
    }

    /// 単精度へ丸めて読み戻した値。
    ///
    /// # 契約
    /// - 後: 単精度で表せる値 @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 登録の値はどれでも (丸めるだけ)
    #[flux_rs::spec(fn(Wide) -> Wide)]
    pub(in crate::win) fn stored(self) -> Wide {
        self.single().wide()
    }

    /// 関数の中で `angle` 番目の角の、sin と cos (FSINCOS)。
    ///
    /// # 契約
    /// - 後: 範囲の外 (2^63 以上) では命令が値を積まないので、cos の場所に元の値、sin の場所に空の登録の不定値が残る @test(sake::guests dxmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 角はどの値でも (範囲は命令が確かめる)
    #[flux_rs::spec(fn(Wide, Angle) -> (Wide, Wide))]
    pub(in crate::win) fn sin_cos(self, angle: Angle) -> (Wide, Wide) {
        let Wide { value, raised, floats } = self;
        match value.trig(Function::SinCos, floats.rounding) {
            Trig::Values(sin, cos) => (Wide::kept(sin, raised, floats), Wide::kept(cos, raised, floats)),
            Trig::OutOfRange => {
                let raised = raised.with(Raised { sse: Exceptions::NONE, x87: Exceptions::INVALID, popped: [angle == Angle::First, angle == Angle::Second] });
                (Wide { value: F80::INDEFINITE, raised, floats }, Wide { value, raised, floats })
            }
        }
    }
}

/// [`Wide`] と、登録か単精度のメモリの値との二項演算。
macro_rules! wide_operator {
    ($trait:ident $method:ident $op:ident $reverse:ident) => {
        // 相手をメモリから直に読む形 (FADD m32 など)。
        impl $trait<Single> for Wide {
            type Output = Wide;
            fn $method(self, other: Single) -> Wide {
                self.with_memory(Arith::$op, other)
            }
        }
        // 一つ目をメモリから直に読む形 (FSUBR m32 など)。
        impl $trait<Wide> for Single {
            type Output = Wide;
            fn $method(self, other: Wide) -> Wide {
                other.with_memory(Arith::$reverse, self)
            }
        }

        impl $trait for Wide {
            type Output = Wide;
            fn $method(self, other: Wide) -> Wide {
                let floats = self.floats;
                Wide::kept(self.value.$method(other.value, floats.precision, floats.rounding), self.raised.with(other.raised), floats)
            }
        }
    };
}
wide_operator!(Add add Add Add);
wide_operator!(Sub sub Sub SubR);
wide_operator!(Mul mul Mul Mul);
wide_operator!(Div div Div DivR);

impl Neg for Wide {
    type Output = Wide;
    fn neg(self) -> Wide {
        Wide { value: self.value.neg(), ..self }
    }
}
