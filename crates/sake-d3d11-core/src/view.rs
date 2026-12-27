//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView) の確かめ方。
//!
//! 受ける組と拒む組、説明を渡さないときの見え方は実機 (guest/d3d11make.golden・d3d11buffers.golden・d3d11lines.golden) の答え。

use crate::unit::Uses;
use super::resource::Subresource;
use sake_num::{Absent, OrAbsent as _};
use super::describe::{DEPTH, Refused, SHADER, TARGET, UNORDERED, Unmeasured};
use super::formats::support;
use super::ten::Profile;
use super::resource::{BIND_DEPTH, BIND_SHADER, BIND_TARGET, BIND_UNORDERED, MISC_CUBE, MISC_RAW, MISC_STRUCTURED, Resource, Shape};
use super::unit::{family, serves, typeless, unit};
use sake_save::Save;
mod making;
pub use making::*;
mod asked;

/// 見え方の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Role {
    /// ID3D11ShaderResourceView。
    #[save(1)]
    Shader,
    /// ID3D11RenderTargetView。
    #[save(2)]
    Target,
    /// ID3D11DepthStencilView。
    #[save(3)]
    Depth,
    /// ID3D11UnorderedAccessView。
    #[save(4)]
    Unordered,
}

/// 見える次元 (種類ごとに番号の違う D3D11_*_DIMENSION の名前)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Dimension {
    /// バッファの要素。
    #[save(1)]
    Elements,
    /// 旗を持つバッファの要素 (D3D11_SRV_DIMENSION_BUFFEREX)。
    #[save(2)]
    Extended,
    /// 1D のテクスチャの一枚目。
    #[save(3)]
    Line,
    /// 1D のテクスチャの枚の並び。
    #[save(4)]
    Lines,
    /// 2D のテクスチャの一枚目。
    #[save(5)]
    Plane,
    /// 2D のテクスチャの枚の並び。
    #[save(6)]
    Planes,
    /// 標本が二つ以上の 2D のテクスチャ。
    #[save(7)]
    Sampled,
    /// 3D のテクスチャ。
    #[save(8)]
    Volume,
    /// 立方体。
    #[save(9)]
    Cube,
    /// 立方体の並び。
    #[save(10)]
    Cubes,
    /// 標本が二つ以上の 2D のテクスチャの枚の並び。
    #[save(11)]
    SampledArray,
}

impl Role {
    /// 要る結び先の旗と、形の使い道。
    ///
    /// # 契約
    /// - 後: 種類の D3D11_BIND_FLAG と D3D11_FORMAT_SUPPORT @test(sake::guests d3d11make::the_default_host_matches_windows)
    const fn needs(self) -> (u32, u32) {
        match self {
            Role::Shader => (BIND_SHADER, SHADER),
            Role::Target => (BIND_TARGET, TARGET),
            Role::Depth => (BIND_DEPTH, DEPTH),
            Role::Unordered => (BIND_UNORDERED, UNORDERED),
        }
    }

    /// 次元 `dimension` の、この種類での番号。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元は `None`
    /// - 後: D3D11_SRV_DIMENSION・D3D11_RTV_DIMENSION・D3D11_DSV_DIMENSION・D3D11_UAV_DIMENSION の番号 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_view_dimensions)
    #[must_use]
    pub const fn number(self, dimension: Dimension) -> Option<u32> {
        match (self, dimension) {
            (Role::Depth, Dimension::Line) => Some(1),
            (Role::Depth, Dimension::Lines) => Some(2),
            (Role::Depth, Dimension::Plane) => Some(3),
            (Role::Depth, Dimension::Planes) => Some(4),
            (Role::Depth, Dimension::Sampled) => Some(5),
            (Role::Depth, Dimension::SampledArray) => Some(6),
            (Role::Depth, _) | (Role::Target | Role::Unordered, Dimension::Cube | Dimension::Cubes | Dimension::Extended) | (Role::Unordered, Dimension::Sampled | Dimension::SampledArray) => None,
            (_, Dimension::Elements) => Some(1),
            (_, Dimension::Line) => Some(2),
            (_, Dimension::Lines) => Some(3),
            (_, Dimension::Plane) => Some(4),
            (_, Dimension::Planes) => Some(5),
            (_, Dimension::Sampled) => Some(6),
            (_, Dimension::SampledArray) => Some(7),
            (_, Dimension::Volume) => Some(8),
            (_, Dimension::Cube) => Some(9),
            (_, Dimension::Cubes) => Some(10),
            (_, Dimension::Extended) => Some(11),
        }
    }

    /// 番号 `number` の次元。
    ///
    /// # 契約
    /// - 拒む: 名前の無い番号は `None`
    /// - 後: [`Role::number`] の逆 @kani(d3d11_view_dimensions)
    #[must_use]
    pub fn dimension(self, number: u32) -> Option<Dimension> {
        [
            Dimension::Elements, Dimension::Line, Dimension::Lines, Dimension::Plane, Dimension::Planes, Dimension::Sampled, Dimension::Volume, Dimension::Cube,
            Dimension::Cubes, Dimension::Extended, Dimension::SampledArray,
        ]
            .into_iter()
            .find(|dimension| self.number(*dimension) == Some(number))
    }
}

impl Dimension {
    /// この次元で見る資源の次元。
    ///
    /// # 契約
    /// - 後: バッファ・1D・2D・3D のどれか @test(sake::guests d3d11lines::the_default_host_matches_windows)
    const fn shape(self) -> Shape {
        match self {
            Dimension::Elements | Dimension::Extended => Shape::Buffer,
            Dimension::Line | Dimension::Lines => Shape::Line,
            Dimension::Plane | Dimension::Planes | Dimension::Sampled | Dimension::SampledArray | Dimension::Cube | Dimension::Cubes => Shape::Plane,
            Dimension::Volume => Shape::Volume,
        }
    }
}

/// D3D11_FORMAT_SUPPORT_BUFFER。
const BUFFER: u32 = 1;
/// D3D11_BUFFEREX_SRV_FLAG_RAW・D3D11_BUFFER_UAV_FLAG_RAW。
const RAW_VIEW: u32 = 1;
/// DXGI_FORMAT_AYUV。
const AYUV: u32 = 100;
/// DXGI_FORMAT_R32_FLOAT。
const R32_FLOAT: u32 = 0x29;
/// DXGI_FORMAT_R32_UINT。
const R32_UINT: u32 = 0x2A;
/// DXGI_FORMAT_R32_SINT。
const R32_SINT: u32 = 0x2B;
/// 順番の無い見え方が R32 の形で見られる、仲間でない型の無い形 (R10G10B10A2・R8G8B8A8・R16G16・B8G8R8A8・B8G8R8X8)。
const WORDS: [u32; 5] = [0x17, 0x1B, 0x21, 0x5A, 0x5C];
/// D3D11_BUFFER_UAV_FLAG_APPEND と D3D11_BUFFER_UAV_FLAG_COUNTER (構造の並びの順番の無い見え方は、どちらか一つまで)。
const COUNTED: u32 = 6;
/// DXGI_FORMAT_R32_TYPELESS。
const R32_TYPELESS: u32 = 39;
/// DXGI_FORMAT_R9G9B9E5_SHAREDEXP。
const SHARED_EXPONENT: u32 = 67;

/// 見える番の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Range {
    /// 最初の段と段の数。
    #[save(1)]
    pub mips: (u32, u32),
    /// 最初の枚と枚の数 (3D のテクスチャの描く先は奥行き、バッファは要素)。
    #[save(2)]
    pub slices: (u32, u32),
}

/// 見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct View<R> {
    /// 種類。
    #[save(1)]
    pub role: Role,
    /// 見る資源。
    #[save(2)]
    pub resource: R,
    /// 形。
    #[save(3)]
    pub format: u32,
    /// 次元。
    #[save(4)]
    pub dimension: Dimension,
    /// 見える番。
    #[save(5)]
    pub range: Range,
    /// 深さの見え方・順番の無いバッファの見え方・旗を持つバッファの見え方の旗 (D3D11_DSV_FLAG・D3D11_BUFFER_UAV_FLAG・D3D11_BUFFEREX_SRV_FLAG)。
    #[save(6)]
    flags: u32,
    /// 追記か数えの旗の付いた順番の無い見え方の、隠れた数え。
    #[save(7, absent = 0)]
    pub count: u32,
}

/// 頼まれた範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 最初の番号。
    pub first: u32,
    /// 数 (全ビット 1 は残りの全て)。
    pub count: u32,
}

#[cfg(test)]
mod tests;
