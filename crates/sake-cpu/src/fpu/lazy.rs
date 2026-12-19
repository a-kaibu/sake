//! 遅延した C1: 最適化の段は、丸めた結果を切り上げたか (状態語の C1) をその場で計算せず、演算と二つの倍精度の値を
//! 状態の記憶に置く。状態を読む所 (ホストへ戻すとき) が、参照実行器と同じ 80 ビットの演算でここから作る。
//!
//! 最適化の段が自ら計算するのは、制御語が 53 ビットの精度・最も近い値への丸め (整数への変換は方向を選ぶ) で、
//! 入力も結果も倍精度の正規化数か 0 のときだけなので、値は倍精度のビットで足りる。

use crate::f80::{F80, Integer, Precision, Rounding};

/// 遅延した C1 の演算 (状態の記憶の番号は [`LazyC1::code`])。値 `a`・`b` は倍精度のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyC1 {
    /// `a + b` (53 ビット、最も近い値)。
    Add,
    /// `a - b`。
    Sub,
    /// `a × b`。
    Mul,
    /// `a ÷ b`。
    Div,
    /// `√a`。
    Sqrt,
    /// FRNDINT: `a` を整数へ (`b` は丸めの方向 RC: 0 から 3)。
    Round,
    /// FST m32: `a` を単精度へ (最も近い値)。
    Single,
    /// FIST・FISTP・FISTTP: `a` を整数へ (`b` は丸めの方向 RC: 0 から 3)。
    Int(Integer),
}

impl LazyC1 {
    /// 全ての演算 (番号の順)。
    pub const ALL: [LazyC1; 10] = [
        LazyC1::Add,
        LazyC1::Sub,
        LazyC1::Mul,
        LazyC1::Div,
        LazyC1::Sqrt,
        LazyC1::Round,
        LazyC1::Single,
        LazyC1::Int(Integer::I16),
        LazyC1::Int(Integer::I32),
        LazyC1::Int(Integer::I64),
    ];

    /// 状態の記憶に置く番号 (1 から 10。0 は「遅延していない」)。
    ///
    /// # 契約
    /// - 後: ALL の位置 + 1 @test(lazy_c1_codes_round_trip)
    #[must_use]
    #[flux_rs::sig(fn(LazyC1) -> u32{v: 1 <= v && v <= 10})]
    pub const fn code(self) -> u32 {
        match self {
            LazyC1::Add => 1,
            LazyC1::Sub => 2,
            LazyC1::Mul => 3,
            LazyC1::Div => 4,
            LazyC1::Sqrt => 5,
            LazyC1::Round => 6,
            LazyC1::Single => 7,
            LazyC1::Int(Integer::I16) => 8,
            LazyC1::Int(Integer::I32) => 9,
            LazyC1::Int(Integer::I64) => 10,
        }
    }

    /// 番号 `code` の演算。
    ///
    /// 篩型で絞らない: 状態の記憶から読んだどの番号も受け、知らない番号は `None` で拒む
    ///
    /// # 契約
    /// - 拒む: 1 から 10 でなければ `None`
    /// - 後: code の逆 @test(lazy_c1_codes_round_trip)
    #[must_use]
    #[flux_rs::sig(fn(u32) -> Option<LazyC1>)]
    pub const fn from_code(code: u32) -> Option<LazyC1> {
        match code {
            1 => Some(LazyC1::Add),
            2 => Some(LazyC1::Sub),
            3 => Some(LazyC1::Mul),
            4 => Some(LazyC1::Div),
            5 => Some(LazyC1::Sqrt),
            6 => Some(LazyC1::Round),
            7 => Some(LazyC1::Single),
            8 => Some(LazyC1::Int(Integer::I16)),
            9 => Some(LazyC1::Int(Integer::I32)),
            10 => Some(LazyC1::Int(Integer::I64)),
            _ => None,
        }
    }

    /// 参照実行器が同じ命令で書く C1 (丸めた結果を切り上げたか)。`a`・`b` は倍精度のビット (整数への変換と FRNDINT の `b` は
    /// 丸めの方向 RC の番号)。
    ///
    /// # 契約
    /// - 後: 80 ビットの演算 (sake-cpu の f80、53 ビットの精度・最も近い値への丸め。整数への変換と FRNDINT は `b` の RC、単精度への変換は最も近い値) が切り上げたか @test(lazy_c1_is_what_the_reference_writes)
    ///
    /// 篩型で絞らない: `a`・`b` は倍精度のどのビットでもよい (丸めの方向は `b` の下位 2 ビットだけを読む)
    #[must_use]
    #[flux_rs::sig(fn(LazyC1, u64, u64) -> bool)]
    pub fn up(self, a: u64, b: u64) -> bool {
        let (x, y) = (F80::from_f64_bits(a).value, F80::from_f64_bits(b).value);
        let (precision, nearest) = (Precision::Double, Rounding::Nearest);
        let [low, ..] = b.to_le_bytes();
        let directed = Rounding::from_control(u16::from(low & 3) << 10);
        match self {
            LazyC1::Add => x.add(y, precision, nearest).up,
            LazyC1::Sub => x.sub(y, precision, nearest).up,
            LazyC1::Mul => x.mul(y, precision, nearest).up,
            LazyC1::Div => x.div(y, precision, nearest).up,
            LazyC1::Sqrt => x.sqrt(precision, nearest).up,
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
        assert_eq!((LazyC1::from_code(0), LazyC1::from_code(11)), (None, None));
    }

    #[test]
    fn lazy_c1_is_what_the_reference_writes() {
        let bits = |x: f64| x.to_bits();
        // 1 / 3 は 53 ビットで切り捨て (C1 = 0)、1 / 10 は切り上げ (C1 = 1)。
        assert!(!LazyC1::Div.up(bits(1.0), bits(3.0)));
        assert!(LazyC1::Div.up(bits(1.0), bits(10.0)));
        // 正確な結果は切り上げない。
        assert!(!LazyC1::Add.up(bits(1.0), bits(2.0)));
        // 2.5 を整数へ: 最も近い偶数 2 は切り捨て、正の方向 (RC = 2) の 3 は切り上げ。
        assert!(!LazyC1::Int(Integer::I32).up(bits(2.5), 0));
        assert!(LazyC1::Int(Integer::I32).up(bits(2.5), 2));
        assert!(LazyC1::Round.up(bits(2.7), 0));
        // f32 へ: 0.1 は切り上げ、0.7 は切り捨て。
        assert!(LazyC1::Single.up(bits(0.1), 0));
        assert!(!LazyC1::Single.up(bits(0.7), 0));
    }
}
