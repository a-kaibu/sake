//! 二つの値の演算の型。

use crate::kind::Kind;

/// 二つの値の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operator {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `<=`
    LessEqual,
    /// `>=`
    GreaterEqual,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `&&`
    And,
    /// `||`
    Or,
    /// `^^`
    Xor,
}

/// 左右の型。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sides {
    pub(crate) left: Kind,
    pub(crate) right: Kind,
}

impl Sides {
    /// 片方だけが `int` の組の、`int` を `float` にした組。
    pub(crate) const fn promoted(self) -> Sides {
        let Sides { left, right } = self;
        match (left.base(), right.base()) {
            (Kind::Int, Kind::Float) => Sides { left: left.floated(), right },
            (Kind::Float, Kind::Int) => Sides { left, right: right.floated() },
            _ => self,
        }
    }
}

impl Operator {
    /// 演算の字句。
    pub(crate) const fn mark(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
            Self::Equal => "==",
            Self::NotEqual | Self::Xor => "!=",
            Self::And => "&&",
            Self::Or => "||",
        }
    }

    /// 線形代数の積か。行列と、行列かベクトルの `*`。
    pub(crate) fn linear(self, sides: Sides) -> bool {
        let Sides { left, right } = sides;
        let matrix = left.shape().is_some() || right.shape().is_some();
        let scalar = [left, right].into_iter().any(|side| matches!(side, Kind::Int | Kind::Float));
        self == Self::Multiply && matrix && !scalar
    }

    /// 1.10 と 1.20 の演算の型。`int` は先に [`Sides::promoted`] で揃える。
    pub(crate) fn result(self, sides: Sides) -> Option<Kind> {
        let Sides { left, right } = sides;
        match self {
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide => self.arithmetic(sides),
            // 大小は数の一つずつ、`==` は同じ型どうし、論理は `bool` どうし。
            Self::Less | Self::Greater | Self::LessEqual | Self::GreaterEqual => (left == right && matches!(left, Kind::Int | Kind::Float)).then_some(Kind::Bool),
            Self::Equal | Self::NotEqual => (left == right).then_some(Kind::Bool),
            Self::And | Self::Or | Self::Xor => (left == Kind::Bool && right == Kind::Bool).then_some(Kind::Bool),
        }
    }

    /// 同じ型か、ベクトルや行列とその成分の型の組の演算の型。`*` だけは行列とベクトルを掛けられる。
    fn arithmetic(self, sides: Sides) -> Option<Kind> {
        let Sides { left, right } = sides;
        let multiply = self == Self::Multiply;
        if left.base() == Kind::Bool || left.base() != right.base() {
            return None;
        }
        match (left.shape(), right.shape()) {
            // 行列の積は線形代数の積。左の列の数と右の行の数が同じ。
            (Some((columns, rows)), Some((across, down))) if multiply => (columns == down).then(|| Kind::matrix(across, rows)).flatten(),
            // 行列とベクトルの積は、行列の側の数とベクトルの大きさが同じ。
            (Some((columns, rows)), None) if right.is_vector() => (multiply && columns == right.components()).then(|| Kind::sized(Kind::Float, rows.into())).flatten(),
            (None, Some((columns, rows))) if left.is_vector() => (multiply && rows == left.components()).then(|| Kind::sized(Kind::Float, columns.into())).flatten(),
            _ => Self::plain(sides),
        }
    }

    /// 同じ型どうしか、片方が成分の型の演算の型。
    fn plain(Sides { left, right }: Sides) -> Option<Kind> {
        match (left, right) {
            (one, scalar) if scalar == one.base() => Some(one),
            (scalar, other) if scalar == other.base() => Some(other),
            (one, other) => (one == other).then_some(one),
        }
    }
}
