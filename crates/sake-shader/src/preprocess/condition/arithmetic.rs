//! 条件の式の演算子の、強さと計算。

/// 2 つの値の演算子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// `||`
    Or,
    /// `&&`
    And,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
    /// `&`
    BitAnd,
    /// `==`
    Equal,
    /// `!=`
    Unequal,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `<=`
    AtMost,
    /// `>=`
    AtLeast,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
}

/// 前に付く演算子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Single {
    /// `!`
    Not,
    /// `-`
    Minus,
    /// `+`
    Plus,
}

/// 演算子の左右の値。
#[derive(Clone, Copy, Debug)]
pub struct Sides {
    /// 左の値。
    pub left: u32,
    /// 右の値。
    pub right: u32,
}

impl Pair {
    /// 記号 `mark` の演算子。
    ///
    /// # 契約
    /// - 拒む: 他の記号なら `None` (`%`・`<<`・`>>`・`~`・`,` は無い) @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 後: 記号ごとの演算子
    pub const fn new(mark: &[u8]) -> Option<Self> {
        match mark {
            b"||" => Some(Self::Or),
            b"&&" => Some(Self::And),
            b"|" => Some(Self::BitOr),
            b"^" => Some(Self::BitXor),
            b"&" => Some(Self::BitAnd),
            b"==" => Some(Self::Equal),
            b"!=" => Some(Self::Unequal),
            b"<" => Some(Self::Less),
            b">" => Some(Self::Greater),
            b"<=" => Some(Self::AtMost),
            b">=" => Some(Self::AtLeast),
            b"+" => Some(Self::Add),
            b"-" => Some(Self::Subtract),
            b"*" => Some(Self::Multiply),
            b"/" => Some(Self::Divide),
            _ => None,
        }
    }

    /// 結び付きの強さ。大きいほど強い。
    ///
    /// # 契約
    /// - 後: C と同じ順 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    pub(super) const fn strength(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::BitOr => 3,
            Self::BitXor => 4,
            Self::BitAnd => 5,
            Self::Equal | Self::Unequal => 6,
            Self::Less | Self::Greater | Self::AtMost | Self::AtLeast => 7,
            Self::Add | Self::Subtract => 8,
            Self::Multiply | Self::Divide => 9,
        }
    }

    /// 左右の値 `sides` の答え。
    ///
    /// # 契約
    /// - 拒む: 0 で割れば `None`
    /// - 後: 符号の無い 32 ビットの答え @kani(d3dcompiler_preprocess_values)
    pub fn apply(self, sides: Sides) -> Option<u32> {
        let Sides { left, right } = sides;
        Some(match self {
            Self::Or => u32::from(left != 0 || right != 0),
            Self::And => u32::from(left != 0 && right != 0),
            Self::BitOr => left | right,
            Self::BitXor => left ^ right,
            Self::BitAnd => left & right,
            Self::Equal => u32::from(left == right),
            Self::Unequal => u32::from(left != right),
            Self::Less => u32::from(left < right),
            Self::Greater => u32::from(left > right),
            Self::AtMost => u32::from(left <= right),
            Self::AtLeast => u32::from(left >= right),
            Self::Add => left.wrapping_add(right),
            Self::Subtract => left.wrapping_sub(right),
            Self::Multiply => left.wrapping_mul(right),
            Self::Divide => return left.checked_div(right),
        })
    }
}

impl Single {
    /// 記号 `mark` の演算子。
    pub(super) const fn new(mark: &[u8]) -> Option<Self> {
        match mark {
            b"!" => Some(Self::Not),
            b"-" => Some(Self::Minus),
            b"+" => Some(Self::Plus),
            _ => None,
        }
    }

    /// 値 `value` の答え。
    ///
    /// # 契約
    /// - 後: 符号の無い 32 ビットの答え @test(sake::guests d3dpreif::the_default_host_matches_windows)
    pub(super) fn apply(self, value: u32) -> u32 {
        match self {
            Self::Not => u32::from(value == 0),
            Self::Minus => value.wrapping_neg(),
            Self::Plus => value,
        }
    }
}
