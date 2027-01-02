//! SSE の単精度の値。

use sake_cpu::QuietNan;

use super::*;

/// 単精度の値。計算は SSE の命令と同じ規則で、演算ごとに単精度へ丸める。
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct Single {
    /// IEEE の単精度のビット。
    pub(super) bits: u32,
    /// この値を求めるまでに起きた旗。
    pub(super) raised: Raised,
    /// 計算の環境。
    pub(super) floats: Floats,
}

impl Single {
    /// 値のビット。
    ///
    /// # 契約
    /// - 後: IEEE の単精度のビット @kani(float_signs)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.bits
    }

    /// 同じ環境の、ビット `bits` の定数。
    ///
    /// # 契約
    /// - 後: ビットが `bits` の、旗の無い値 @kani(float_signs)
    pub const fn like(self, bits: u32) -> Single {
        self.floats.single(bits)
    }

    /// 旗 `raised` の起きた後の、同じ値。
    ///
    /// # 契約
    /// - 後: ビットは同じで、旗に `raised` を足した値 @kani(float_signs)
    pub const fn after(self, raised: Raised) -> Single {
        Single { raised: self.raised.with(raised), ..self }
    }

    /// 命令 `op` の結果。
    ///
    /// # 契約
    /// - 後: 単精度へ丸めた結果で、二つの値の旗と演算の旗を持つ @test(sake::guests dxmath::the_default_host_matches_windows)
    fn apply(self, op: Float, other: Single) -> Single {
        let result = sse::float(op, Size::Single, Operands { a: u64::from(self.bits), b: u64::from(other.bits) }, self.floats.mode);
        self.like(low32(result.bits)).after(self.raised.with(other.raised).with(Raised::sse(result.raised)))
    }

    /// 逆数の近似 (RCPSS)。
    ///
    /// # 契約
    /// - 後: CPU の近似の値。例外は起こさない @test(sake::guests dxnear::the_default_host_matches_windows)
    pub fn reciprocal(self) -> Single {
        Single { bits: ieee::reciprocal(self.bits), ..self }
    }

    /// 平方根の逆数の近似 (RSQRTSS)。
    ///
    /// # 契約
    /// - 後: CPU の近似の値。例外は起こさない @test(sake::guests dxnear::the_default_host_matches_windows)
    pub fn reciprocal_root(self) -> Single {
        Single { bits: ieee::reciprocal_root(self.bits), ..self }
    }

    /// x87 の登録に読んだ値 (FLD m32)。
    ///
    /// # 契約
    /// - 後: 同じ値。SNaN は静かになり、非正規化数と SNaN の例外が旗に残る @test(sake::guests dxmath::the_default_host_matches_windows)
    pub fn wide(self) -> Wide {
        let loaded = F80::from_f32_bits(self.bits);
        Wide::kept(loaded, self.raised, self.floats)
    }

    /// x87 の登録を通して写した値 (FLD m32 と FSTP m32)。
    ///
    /// # 契約
    /// - 後: 同じ値。SNaN は静かになる @test(sake::guests dxmath::the_default_host_matches_windows)
    pub fn copied(self) -> Single {
        self.wide().single()
    }

    /// `other` との大小 (NaN なら `None`) と、比べるまでに起きた旗 (COMISS)。
    ///
    /// # 契約
    /// - 後: 大小と、二つの値の旗に比較の旗を足したもの @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub fn order(self, other: Single) -> (Option<Ordering>, Raised) {
        let (order, raised) = ieee::compare(Size::Single, Operands { a: u64::from(self.bits), b: u64::from(other.bits) }, QuietNan::Raises, self.floats.mode);
        (order, self.raised.with(other.raised).with(Raised::sse(raised)))
    }

    /// `other` との大きい方 (MAXSS)。等しいか NaN なら `other`。
    ///
    /// # 契約
    /// - 後: `self` の方が大きいときだけ `self` で、二つの値の旗に比較の旗を足した値 @test(sake::guests x3dplace::the_default_host_matches_windows)
    pub fn max(self, other: Single) -> Single {
        self.apply(Float::Max, other)
    }

    /// 0 か (符号は問わない。NaN は 0 でない) と、比べるまでに起きた旗。x87 で比べる (FLD m32 と FCOMP)。
    ///
    /// # 契約
    /// - 後: 0 と等しいかと、値の旗に読み込みと比較の旗を足したもの @test(sake::guests dxmath::the_default_host_matches_windows)
    #[must_use]
    pub fn is_zero(self) -> (bool, Raised) {
        let (loaded, zero) = (self.wide(), self.floats.integer(0));
        let (order, raised) = loaded.value.compare(zero.value, QuietNan::Raises);
        (order == Some(Ordering::Equal), loaded.raised.with(Raised::x87(raised)))
    }

    /// 符号を除いた値 (符号のビットを消す)。
    ///
    /// # 契約
    /// - 後: 符号のビットだけを消した値 @kani(float_signs)
    pub const fn abs(self) -> Single {
        Single { bits: self.bits & !SIGN, ..self }
    }

    /// `negative` なら符号を変えた値。
    ///
    /// # 契約
    /// - 後: `negative` なら符号のビットだけを変えた値、でなければ同じ値 @kani(float_signs)
    pub const fn negated_if(self, negative: bool) -> Single {
        if negative { Single { bits: self.bits ^ SIGN, ..self } } else { self }
    }

    /// 符号のビットが立っているか。
    ///
    /// # 契約
    /// - 後: 符号のビット @kani(float_signs)
    #[must_use]
    pub const fn negative(self) -> bool {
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
