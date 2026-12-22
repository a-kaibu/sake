//! 遅延した C1: 最適化の段は、丸めた結果を切り上げたか (状態語の C1) をその場で計算せず、演算と二つの倍精度の値を
//! 状態の記憶に置く。状態を読む所 (ホストへ戻すとき) が、参照実行器と同じ 80 ビットの演算でここから作る。
//!
//! 最適化の段が f64 で計算するのは、制御語が 53 ビットか 24 ビットの精度・最も近い値への丸め (整数への変換は方向を選ぶ) で、
//! 入力も結果も倍精度の正規化数か 0 のときだけなので、値は倍精度のビットで足りる。

use crate::f80::{F80, Integer, Precision, Rounding};
use crate::ieee::Size;

/// 制御語の精度で丸める計算。値 `a`・`b` は [`LazyC1`] と同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calc {
    /// `a + b`。
    Add,
    /// `a - b`。
    Sub,
    /// `a × b`。
    Mul,
    /// `a ÷ b`。
    Div,
    /// `√a`。
    Sqrt,
}

/// 遅延した C1 の演算 (状態の記憶の番号は [`LazyC1::code`])。値 `a`・`b` は倍精度のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyC1 {
    /// 計算の結果を、倍精度なら 53 ビット、単精度なら 24 ビットの最も近い値へ丸める。
    Calc(Calc, Size),
    /// FRNDINT: `a` を整数へ (`b` は丸めの方向 RC: 0 から 3)。
    Round,
    /// FST m32: `a` を単精度へ (最も近い値)。
    Single,
    /// FIST・FISTP・FISTTP: `a` を整数へ (`b` は丸めの方向 RC: 0 から 3)。
    Int(Integer),
}

impl LazyC1 {
    /// 全ての演算 (番号の順)。
    pub const ALL: [LazyC1; 15] = [
        LazyC1::Calc(Calc::Add, Size::Double),
        LazyC1::Calc(Calc::Sub, Size::Double),
        LazyC1::Calc(Calc::Mul, Size::Double),
        LazyC1::Calc(Calc::Div, Size::Double),
        LazyC1::Calc(Calc::Sqrt, Size::Double),
        LazyC1::Calc(Calc::Add, Size::Single),
        LazyC1::Calc(Calc::Sub, Size::Single),
        LazyC1::Calc(Calc::Mul, Size::Single),
        LazyC1::Calc(Calc::Div, Size::Single),
        LazyC1::Calc(Calc::Sqrt, Size::Single),
        LazyC1::Round,
        LazyC1::Single,
        LazyC1::Int(Integer::I16),
        LazyC1::Int(Integer::I32),
        LazyC1::Int(Integer::I64),
    ];

    /// 状態の記憶に置く番号 (1 から 15。0 は「遅延していない」)。
    ///
    /// # 契約
    /// - 後: ALL の位置 + 1 @test(lazy_c1_codes_round_trip)
    #[must_use]
    #[flux_rs::sig(fn(LazyC1) -> u32{v: 1 <= v && v <= 15})]
    pub const fn code(self) -> u32 {
        match self {
            LazyC1::Calc(Calc::Add, Size::Double) => 1,
            LazyC1::Calc(Calc::Sub, Size::Double) => 2,
            LazyC1::Calc(Calc::Mul, Size::Double) => 3,
            LazyC1::Calc(Calc::Div, Size::Double) => 4,
            LazyC1::Calc(Calc::Sqrt, Size::Double) => 5,
            LazyC1::Calc(Calc::Add, Size::Single) => 6,
            LazyC1::Calc(Calc::Sub, Size::Single) => 7,
            LazyC1::Calc(Calc::Mul, Size::Single) => 8,
            LazyC1::Calc(Calc::Div, Size::Single) => 9,
            LazyC1::Calc(Calc::Sqrt, Size::Single) => 10,
            LazyC1::Round => 11,
            LazyC1::Single => 12,
            LazyC1::Int(Integer::I16) => 13,
            LazyC1::Int(Integer::I32) => 14,
            LazyC1::Int(Integer::I64) => 15,
        }
    }

    /// 番号 `code` の演算。
    ///
    /// 篩型で絞らない: 状態の記憶から読んだどの番号も受け、知らない番号は `None` で拒む
    ///
    /// # 契約
    /// - 拒む: 1 から 15 でなければ `None`
    /// - 後: code の逆 @test(lazy_c1_codes_round_trip)
    #[must_use]
    #[flux_rs::sig(fn(u32) -> Option<LazyC1>)]
    pub const fn from_code(code: u32) -> Option<LazyC1> {
        match code {
            1 => Some(LazyC1::Calc(Calc::Add, Size::Double)),
            2 => Some(LazyC1::Calc(Calc::Sub, Size::Double)),
            3 => Some(LazyC1::Calc(Calc::Mul, Size::Double)),
            4 => Some(LazyC1::Calc(Calc::Div, Size::Double)),
            5 => Some(LazyC1::Calc(Calc::Sqrt, Size::Double)),
            6 => Some(LazyC1::Calc(Calc::Add, Size::Single)),
            7 => Some(LazyC1::Calc(Calc::Sub, Size::Single)),
            8 => Some(LazyC1::Calc(Calc::Mul, Size::Single)),
            9 => Some(LazyC1::Calc(Calc::Div, Size::Single)),
            10 => Some(LazyC1::Calc(Calc::Sqrt, Size::Single)),
            11 => Some(LazyC1::Round),
            12 => Some(LazyC1::Single),
            13 => Some(LazyC1::Int(Integer::I16)),
            14 => Some(LazyC1::Int(Integer::I32)),
            15 => Some(LazyC1::Int(Integer::I64)),
            _ => None,
        }
    }

    /// 参照実行器が同じ命令で書く C1 (丸めた結果を切り上げたか)。`a`・`b` は倍精度のビット (整数への変換と FRNDINT の `b` は
    /// 丸めの方向 RC の番号)。
    ///
    /// # 契約
    /// - 後: 80 ビットの演算 (sake-cpu の f80、倍精度なら 53 ビット、単精度なら 24 ビットの精度・最も近い値への丸め。整数への変換と FRNDINT は `b` の RC、単精度への変換は最も近い値) が切り上げたか @test(lazy_c1_is_what_the_reference_writes)
    ///
    /// 篩型で絞らない: `a`・`b` は倍精度のどのビットでもよい (丸めの方向は `b` の下位 2 ビットだけを読む)
    #[must_use]
    #[flux_rs::sig(fn(LazyC1, u64, u64) -> bool)]
    pub fn up(self, a: u64, b: u64) -> bool {
        let (x, y) = (F80::from_f64_bits(a).value, F80::from_f64_bits(b).value);
        let nearest = Rounding::Nearest;
        let [low, ..] = b.to_le_bytes();
        let directed = Rounding::from_control(u16::from(low & 3) << 10);
        match self {
            LazyC1::Calc(calc, size) => {
                let precision = match size {
                    Size::Single => Precision::Single,
                    Size::Double => Precision::Double,
                };
                match calc {
                    Calc::Add => x.add(y, precision, nearest),
                    Calc::Sub => x.sub(y, precision, nearest),
                    Calc::Mul => x.mul(y, precision, nearest),
                    Calc::Div => x.div(y, precision, nearest),
                    Calc::Sqrt => x.sqrt(precision, nearest),
                }
                .up
            }
            LazyC1::Round => x.round_int(directed).up,
            LazyC1::Single => x.to_f32_bits(nearest).2,
            LazyC1::Int(integer) => x.to_int(integer, directed).2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_c1_codes_round_trip() {
        for (index, op) in (1u32..).zip(LazyC1::ALL) {
            assert_eq!((op.code(), LazyC1::from_code(op.code())), (index, Some(op)));
        }
        assert_eq!((LazyC1::from_code(0), LazyC1::from_code(16)), (None, None));
    }

    #[test]
    fn lazy_c1_is_what_the_reference_writes() {
        let bits = |x: f64| x.to_bits();
        // 1 / 3 は 53 ビットで切り捨て (C1 = 0)、1 / 10 は切り上げ (C1 = 1)。
        let divided = |size, by: f64| LazyC1::Calc(Calc::Div, size).up(bits(1.0), bits(by));
        assert_eq!([divided(Size::Double, 3.0), divided(Size::Double, 10.0)], [false, true]);
        // 24 ビットでは 1 / 3 も 1 / 10 も切り上げ、1 / 25 は切り捨て。
        assert_eq!([divided(Size::Single, 3.0), divided(Size::Single, 10.0), divided(Size::Single, 25.0)], [true, true, false]);
        // 正確な結果は切り上げない。
        assert!(!LazyC1::Calc(Calc::Add, Size::Double).up(bits(1.0), bits(2.0)));
        // 2.5 を整数へ: 最も近い偶数 2 は切り捨て、正の方向 (RC = 2) の 3 は切り上げ。
        assert!(!LazyC1::Int(Integer::I32).up(bits(2.5), 0));
        assert!(LazyC1::Int(Integer::I32).up(bits(2.5), 2));
        assert!(LazyC1::Round.up(bits(2.7), 0));
        // f32 へ: 0.1 は切り上げ、0.7 は切り捨て。
        assert!(LazyC1::Single.up(bits(0.1), 0));
        assert!(!LazyC1::Single.up(bits(0.7), 0));
    }
}
