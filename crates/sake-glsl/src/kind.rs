//! 値の型と、二つの値の演算の型。

use sake_save::Save;
use crate::tokens::Version;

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
    /// `ivec2`
    Ivec2,
    /// `ivec3`
    Ivec3,
    /// `ivec4`
    Ivec4,
    /// `bvec2`
    Bvec2,
    /// `bvec3`
    Bvec3,
    /// `bvec4`
    Bvec4,
    /// `mat2`
    Mat2,
    /// `mat3`
    Mat3,
    /// `mat4`
    Mat4,
    /// `mat2x3` (2 列 3 行)
    Mat2x3,
    /// `mat2x4`
    Mat2x4,
    /// `mat3x2`
    Mat3x2,
    /// `mat3x4`
    Mat3x4,
    /// `mat4x2`
    Mat4x2,
    /// `mat4x3`
    Mat4x3,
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
        match (left.base(), right.base()) {
            (Kind::Int, Kind::Float) => Sides { left: left.floated(), right },
            (Kind::Float, Kind::Int) => Sides { left, right: right.floated() },
            _ => self,
        }
    }
}

impl Kind {
    /// 型の名前から。
    pub(crate) const fn named(text: &[u8], version: Version) -> Option<Self> {
        match text {
            // 1.20 からの、行列の別の名前 (guest/gl2texmatrix) と、正方でない行列。
            b"mat2x2" if matches!(version, Version::V120) => Some(Self::Mat2),
            b"mat3x3" if matches!(version, Version::V120) => Some(Self::Mat3),
            b"mat4x4" if matches!(version, Version::V120) => Some(Self::Mat4),
            b"mat2x3" if matches!(version, Version::V120) => Some(Self::Mat2x3),
            b"mat2x4" if matches!(version, Version::V120) => Some(Self::Mat2x4),
            b"mat3x2" if matches!(version, Version::V120) => Some(Self::Mat3x2),
            b"mat3x4" if matches!(version, Version::V120) => Some(Self::Mat3x4),
            b"mat4x2" if matches!(version, Version::V120) => Some(Self::Mat4x2),
            b"mat4x3" if matches!(version, Version::V120) => Some(Self::Mat4x3),
            b"int" => Some(Self::Int),
            b"bool" => Some(Self::Bool),
            b"float" => Some(Self::Float),
            b"vec2" => Some(Self::Vec2),
            b"vec3" => Some(Self::Vec3),
            b"vec4" => Some(Self::Vec4),
            b"ivec2" => Some(Self::Ivec2),
            b"ivec3" => Some(Self::Ivec3),
            b"ivec4" => Some(Self::Ivec4),
            b"bvec2" => Some(Self::Bvec2),
            b"bvec3" => Some(Self::Bvec3),
            b"bvec4" => Some(Self::Bvec4),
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
            Self::Ivec2 => "int2",
            Self::Ivec3 => "int3",
            Self::Ivec4 => "int4",
            Self::Bvec2 => "bool2",
            Self::Bvec3 => "bool3",
            Self::Bvec4 => "bool4",
            Self::Mat2 => "float2x2",
            Self::Mat3 => "float3x3",
            Self::Mat4 => "float4x4",
            // HLSL の型は行が先。列ごとのレジスタは、列の優先の詰め方。
            Self::Mat2x3 => "float3x2",
            Self::Mat2x4 => "float4x2",
            Self::Mat3x2 => "float2x3",
            Self::Mat3x4 => "float4x3",
            Self::Mat4x2 => "float2x4",
            Self::Mat4x3 => "float3x4",
            Self::Sampler2D => "Texture2D",
        }
    }

    /// 成分の数。
    #[must_use]
    pub const fn components(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Sampler2D => 1,
            Self::Vec2 | Self::Ivec2 | Self::Bvec2 => 2,
            Self::Vec3 | Self::Ivec3 | Self::Bvec3 => 3,
            Self::Vec4 | Self::Ivec4 | Self::Bvec4 | Self::Mat2 => 4,
            Self::Mat2x3 | Self::Mat3x2 => 6,
            Self::Mat2x4 | Self::Mat4x2 => 8,
            Self::Mat3 => 9,
            Self::Mat3x4 | Self::Mat4x3 => 12,
            Self::Mat4 => 16,
        }
    }

    /// 行列の (列の数、行の数)。行列でなければ `None`。
    #[must_use]
    pub const fn shape(self) -> Option<(u8, u8)> {
        match self {
            Self::Mat2 => Some((2, 2)),
            Self::Mat3 => Some((3, 3)),
            Self::Mat4 => Some((4, 4)),
            Self::Mat2x3 => Some((2, 3)),
            Self::Mat2x4 => Some((2, 4)),
            Self::Mat3x2 => Some((3, 2)),
            Self::Mat3x4 => Some((3, 4)),
            Self::Mat4x2 => Some((4, 2)),
            Self::Mat4x3 => Some((4, 3)),
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Sampler2D => None,
        }
    }

    /// `columns` 列 `rows` 行の行列の型。
    pub(crate) const fn matrix(columns: u8, rows: u8) -> Option<Self> {
        match (columns, rows) {
            (2, 2) => Some(Self::Mat2),
            (3, 3) => Some(Self::Mat3),
            (4, 4) => Some(Self::Mat4),
            (2, 3) => Some(Self::Mat2x3),
            (2, 4) => Some(Self::Mat2x4),
            (3, 2) => Some(Self::Mat3x2),
            (3, 4) => Some(Self::Mat3x4),
            (4, 2) => Some(Self::Mat4x2),
            (4, 3) => Some(Self::Mat4x3),
            _ => None,
        }
    }

    /// ベクトルか。
    pub(crate) const fn is_vector(self) -> bool {
        matches!(self, Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4)
    }

    /// 成分の型。行列の成分は小数。
    #[must_use]
    pub const fn base(self) -> Self {
        match self {
            Self::Int | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 => Self::Int,
            Self::Bool | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 => Self::Bool,
            Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Mat2 | Self::Mat3 | Self::Mat4 | Self::Mat2x3 | Self::Mat2x4 | Self::Mat3x2 | Self::Mat3x4 | Self::Mat4x2 | Self::Mat4x3 | Self::Sampler2D => Self::Float,
        }
    }

    /// 同じ大きさで成分が小数の型。整数のほかはそのまま。
    pub(crate) const fn floated(self) -> Self {
        match self {
            Self::Int => Self::Float,
            Self::Ivec2 => Self::Vec2,
            Self::Ivec3 => Self::Vec3,
            Self::Ivec4 => Self::Vec4,
            Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Mat2 | Self::Mat3 | Self::Mat4 | Self::Mat2x3 | Self::Mat2x4 | Self::Mat3x2 | Self::Mat3x4 | Self::Mat4x2 | Self::Mat4x3 | Self::Sampler2D => self,
        }
    }

    /// 一様変数が使う定数のレジスタの数。行列は列ごと。
    #[must_use]
    pub const fn registers(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Sampler2D => 1,
            Self::Mat2 | Self::Mat2x3 | Self::Mat2x4 => 2,
            Self::Mat3 | Self::Mat3x2 | Self::Mat3x4 => 3,
            Self::Mat4 | Self::Mat4x2 | Self::Mat4x3 => 4,
        }
    }

    /// 成分の型が `base` の、`components` 個の型。
    pub(crate) const fn sized(base: Self, components: usize) -> Option<Self> {
        let base = base.base();
        let [one, two, three, four] = if matches!(base, Self::Int) {
            [Self::Int, Self::Ivec2, Self::Ivec3, Self::Ivec4]
        } else if matches!(base, Self::Bool) {
            [Self::Bool, Self::Bvec2, Self::Bvec3, Self::Bvec4]
        } else {
            [Self::Float, Self::Vec2, Self::Vec3, Self::Vec4]
        };
        match components {
            1 => Some(one),
            2 => Some(two),
            3 => Some(three),
            4 => Some(four),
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
