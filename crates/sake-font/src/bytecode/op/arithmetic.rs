//! 計算の命令。

use super::*;

/// 二つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// LT。
    Less,
    /// LTEQ。
    AtMost,
    /// GT。
    Greater,
    /// GTEQ。
    AtLeast,
    /// EQ。
    Equal,
    /// NEQ。
    Unequal,
    /// AND。
    And,
    /// OR。
    Or,
    /// ADD。
    Add,
    /// SUB。
    Subtract,
    /// DIV。
    Divide,
    /// MUL。
    Multiply,
    /// MAX。
    Maximum,
    /// MIN。
    Minimum,
}

/// 一つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// NEG。
    Negate,
    /// FLOOR。
    Floor,
    /// CEILING。
    Ceiling,
    /// ABS。
    Absolute,
    /// NOT。
    Not,
    /// NROUND (値のまま)。
    Keep,
}

/// 積んだ二つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stacked {
    /// 先に積んだ値。
    pub below: i64,
    /// 後に積んだ値。
    pub top: i64,
}

impl Binary {
    /// 先に積んだ値 a と後に積んだ値 b の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 比べる命令は 1 か 0、他は和と差 (a - b) @kani(gdi_bytecode_values)
    pub fn of(self, stacked: Stacked) -> Option<i64> {
        let Stacked { below: a, top: b } = stacked;
        let truth = match self {
            Binary::Less => a < b,
            Binary::Greater => a > b,
            Binary::And => a != 0 && b != 0,
            Binary::Or => a != 0 || b != 0,
            Binary::AtMost => a <= b,
            Binary::AtLeast => a >= b,
            Binary::Equal => a == b,
            Binary::Unequal => a != b,
            Binary::Add => return a.checked_add(b),
            Binary::Subtract => return a.checked_sub(b),
            // 26.6 の割り算は 0 の方へ、掛け算は半分を 0 から遠い方へ丸める (FreeType)。
            Binary::Divide => return match a.checked_mul(PIXEL) {
                Some(wide) => wide.checked_div(b),
                None => None,
            },
            Binary::Multiply => return muldiv(a, b, PIXEL),
            Binary::Maximum => return Some(if a > b { a } else { b }),
            Binary::Minimum => return Some(if a < b { a } else { b }),
        };
        Some(i64::from(truth))
    }
}

impl Unary {
    /// 値 `a` の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 符号の反対、`a` 以下の最大の画素の整数、`a` 以上の最小の画素の整数 @kani(gdi_bytecode_values)
    pub fn of(self, a: i64) -> Option<i64> {
        match self {
            Unary::Keep => Some(a),
            Unary::Not => Some(i64::from(a == 0)),
            Unary::Absolute => a.checked_abs(),
            Unary::Negate => a.checked_neg(),
            Unary::Floor => floor_div(a, PIXEL).checked_mul(PIXEL),
            Unary::Ceiling => floor_div(a.checked_add(PIXEL.saturating_sub(1))?, PIXEL).checked_mul(PIXEL),
        }
    }
}
