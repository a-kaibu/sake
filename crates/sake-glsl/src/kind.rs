//! 値の型と、二つの値の演算の型。

use sake_save::Save;

/// 値の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// `int`
    Int,
    /// `bool`
    Bool,
    /// `float`
    Float,
    /// `vec2`
    Vec2,
    /// `vec3`
    Vec3,
    /// `vec4`
    Vec4,
    /// `mat2`
    Mat2,
    /// `mat3`
    Mat3,
    /// `mat4`
    Mat4,
    /// `sampler2D`。一様変数だけで、式の値にはならない。
    Sampler2D,
}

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
        match (left, right) {
            (Kind::Int, Kind::Int) => self,
            (Kind::Int, _) => Sides { left: Kind::Float, right },
            (_, Kind::Int) => Sides { left, right: Kind::Float },
            _ => self,
        }
    }
}

impl Kind {
    /// 型の名前から。
    pub(crate) const fn named(text: &[u8]) -> Option<Self> {
        match text {
            b"int" => Some(Self::Int),
            b"bool" => Some(Self::Bool),
            b"float" => Some(Self::Float),
            b"vec2" => Some(Self::Vec2),
            b"vec3" => Some(Self::Vec3),
            b"vec4" => Some(Self::Vec4),
            b"mat2" => Some(Self::Mat2),
            b"mat3" => Some(Self::Mat3),
            b"mat4" => Some(Self::Mat4),
            _ => None,
        }
    }

    /// HLSL の型の名前。
    pub(crate) const fn hlsl(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Bool => "bool",
            Self::Float => "float",
            Self::Vec2 => "float2",
            Self::Vec3 => "float3",
            Self::Vec4 => "float4",
            Self::Mat2 => "float2x2",
            Self::Mat3 => "float3x3",
            Self::Mat4 => "float4x4",
            Self::Sampler2D => "Texture2D",
        }
    }

    /// 成分の数。
    #[must_use]
    pub const fn components(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Sampler2D => 1,
            Self::Vec2 => 2,
            Self::Vec3 => 3,
            Self::Vec4 | Self::Mat2 => 4,
            Self::Mat3 => 9,
            Self::Mat4 => 16,
        }
    }

    /// 行列の一辺の長さ。行列でなければ `None`。
    #[must_use]
    pub const fn order(self) -> Option<u8> {
        match self {
            Self::Mat2 => Some(2),
            Self::Mat3 => Some(3),
            Self::Mat4 => Some(4),
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Sampler2D => None,
        }
    }

    /// ベクトルか。
    pub(crate) const fn is_vector(self) -> bool {
        matches!(self, Self::Vec2 | Self::Vec3 | Self::Vec4)
    }

    /// 一様変数が使う定数のレジスタの数。行列は列ごと。
    #[must_use]
    pub const fn registers(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Sampler2D => 1,
            Self::Mat2 => 2,
            Self::Mat3 => 3,
            Self::Mat4 => 4,
        }
    }

    /// `components` 個の小数の型。
    pub(crate) const fn of_components(components: usize) -> Option<Self> {
        match components {
            1 => Some(Self::Float),
            2 => Some(Self::Vec2),
            3 => Some(Self::Vec3),
            4 => Some(Self::Vec4),
            _ => None,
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
        let matrix = left.order().is_some() || right.order().is_some();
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

    /// 同じ型か、ベクトルや行列と小数の組の演算の型。`*` だけは行列とベクトルを掛けられる。
    fn arithmetic(self, sides: Sides) -> Option<Kind> {
        let Sides { left, right } = sides;
        let multiply = self == Self::Multiply;
        match (left, right) {
            (Kind::Int, Kind::Int) => Some(Kind::Int),
            (Kind::Bool | Kind::Int, _) | (_, Kind::Bool | Kind::Int) => None,
            (matrix, vector) | (vector, matrix) if vector.is_vector() && matrix.order().is_some() => (multiply && matrix.order() == Some(vector.components())).then_some(vector),
            (one, Kind::Float) => Some(one),
            (Kind::Float, other) => Some(other),
            (one, other) => (one == other).then_some(one),
        }
    }
}
