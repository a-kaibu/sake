//! x87 の登録の上の値。

use super::*;

/// x87 の登録の値。演算ごとに制御語の精度へ丸め、指数の範囲は 80 ビットのまま。
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct Wide {
    /// 登録の値。
    pub(super) value: F80,
    /// この値を求めるまでに起きた旗。
    pub(super) raised: Raised,
    /// 計算の環境。
    pub(super) floats: Floats,
}

impl Wide {
    /// 演算の結果 `result` の、それまでの旗が `raised` の値。
    ///
    /// # 契約
    /// - 後: 結果の値で、`raised` に演算の旗を足した旗を持つ @test(sake::guests dxmath::the_default_host_matches_windows)
    pub(super) const fn kept(result: Rounded, raised: Raised, floats: Floats) -> Wide {
        Wide { value: result.value, raised: raised.with(Raised::x87(result.raised)), floats }
    }

    /// 登録の値と、メモリの単精度 `other` の演算 `op` (FADD m32 など)。
    ///
    /// # 契約
    /// - 後: 制御語の精度へ丸めた結果。SNaN を静かにせずに NaN を選ぶ @test(sake::guests dxmath::the_default_host_matches_windows)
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
    pub fn single(self) -> Single {
        let (bits, raised, _) = self.value.to_f32_bits(self.floats.rounding);
        self.floats.single(bits).after(self.raised.with(Raised::x87(raised)))
    }

    /// 単精度へ丸めて読み戻した値。
    ///
    /// # 契約
    /// - 後: 単精度で表せる値 @test(sake::guests dxmath::the_default_host_matches_windows)
    pub fn stored(self) -> Wide {
        self.single().wide()
    }

    /// 関数の中で `angle` 番目の角の、sin と cos (FSINCOS)。
    ///
    /// # 契約
    /// - 後: 範囲の外 (2^63 以上) では命令が値を積まないので、cos の場所に元の値、sin の場所に空の登録の不定値が残る @test(sake::guests dxmath::the_default_host_matches_windows)
    pub fn sin_cos(self, angle: Angle) -> (Wide, Wide) {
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
