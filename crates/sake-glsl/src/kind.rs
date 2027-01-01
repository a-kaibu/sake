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
    /// `sampler1D`。一様変数だけで、式の値にはならない。高さ 1 の 2 次元のテクスチャとして引く。
    Sampler1D,
}

impl Kind {
    /// テクスチャを引く型か。
    ///
    /// # 契約
    /// - 後: `sampler1D` と `sampler2D` だけ真 @test(samplers_are_told_apart)
    #[must_use]
    pub const fn is_sampler(self) -> bool {
        matches!(self, Self::Sampler1D | Self::Sampler2D)
    }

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
            Self::Sampler2D | Self::Sampler1D => "Texture2D",
        }
    }

    /// 成分の数。
    #[must_use]
    pub const fn components(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Sampler2D | Self::Sampler1D => 1,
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
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Sampler2D | Self::Sampler1D => None,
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
            Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Mat2 | Self::Mat3 | Self::Mat4 | Self::Mat2x3 | Self::Mat2x4 | Self::Mat3x2 | Self::Mat3x4 | Self::Mat4x2 | Self::Mat4x3 | Self::Sampler2D | Self::Sampler1D => Self::Float,
        }
    }

    /// 同じ大きさで成分が小数の型。整数のほかはそのまま。
    pub(crate) const fn floated(self) -> Self {
        match self {
            Self::Int => Self::Float,
            Self::Ivec2 => Self::Vec2,
            Self::Ivec3 => Self::Vec3,
            Self::Ivec4 => Self::Vec4,
            Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Mat2 | Self::Mat3 | Self::Mat4 | Self::Mat2x3 | Self::Mat2x4 | Self::Mat3x2 | Self::Mat3x4 | Self::Mat4x2 | Self::Mat4x3 | Self::Sampler2D | Self::Sampler1D => self,
        }
    }

    /// 一様変数が使う定数のレジスタの数。行列は列ごと。
    #[must_use]
    pub const fn registers(self) -> u8 {
        match self {
            Self::Int | Self::Bool | Self::Float | Self::Vec2 | Self::Vec3 | Self::Vec4 | Self::Ivec2 | Self::Ivec3 | Self::Ivec4 | Self::Bvec2 | Self::Bvec3 | Self::Bvec4 | Self::Sampler2D | Self::Sampler1D => 1,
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
