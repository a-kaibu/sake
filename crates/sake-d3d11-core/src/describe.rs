//! 資源の説明 (D3D11_BUFFER_DESC・D3D11_TEXTURE1D_DESC・D3D11_TEXTURE2D_DESC・D3D11_TEXTURE3D_DESC) の確かめ方。
//!
//! 受ける組と拒む組は実機 (guest/d3d11make.golden) の答え。

use crate::unit::Uses;
use sake_ordered::BTreeMap;
use super::formats::{quality, samples as table, support};
use super::layout::{Chain, Level, layout};
use super::resource::{BIND_CONSTANT, BIND_DEPTH, BIND_INDEX, BIND_SHADER, BIND_STREAM, BIND_TARGET, BIND_UNORDERED, BIND_VERTEX, CPU_READ, CPU_WRITE, MISC_CLAMP, MISC_CUBE, MISC_INDIRECT, MISC_MIPS, MISC_RAW, MISC_SHARED_NT, MISC_SHARING, MISC_STRUCTURED, NORMAL, Resource, Shape, Usage};
use super::unit::{Block, Unit, serves, unit};
mod shapes;
pub use shapes::*;

/// D3D11_FORMAT_SUPPORT_TEXTURE1D。
const TEXTURE_1D: u32 = 0x10;
/// D3D11_FORMAT_SUPPORT_TEXTURE2D。
const TEXTURE_2D: u32 = 0x20;
/// D3D11_FORMAT_SUPPORT_TEXTURE3D。
const TEXTURE_3D: u32 = 0x40;
/// D3D11_FORMAT_SUPPORT_SHADER_LOAD と SHADER_SAMPLE。
pub const SHADER: u32 = 0x300;
/// D3D11_FORMAT_SUPPORT_MIP_AUTOGEN。
pub const AUTOGEN: u32 = 0x2000;
/// D3D11_FORMAT_SUPPORT_RENDER_TARGET。
pub const TARGET: u32 = 0x4000;
/// D3D11_FORMAT_SUPPORT_DEPTH_STENCIL。
pub const DEPTH: u32 = 0x1_0000;
/// D3D11_FORMAT_SUPPORT_TYPED_UNORDERED_ACCESS_VIEW。
pub const UNORDERED: u32 = 0x200_0000;

/// 測った 2D のテクスチャの一辺の上限 (16385 も受ける)。
const LONGEST: u32 = 16385;
/// 3D のテクスチャの一辺の上限。
const DEEPEST: u32 = 2048;
/// 2D のテクスチャの枚の上限。
const MOST_SLICES: u32 = 2048;
/// DXGI_FORMAT_B8G8R8X8_TYPELESS。
const BGRX_TYPELESS: u32 = 0x5C;
/// DXGI_FORMAT_R8G8B8A8_UNORM_SRGB。
const RGBA_SRGB: u32 = 0x1D;
/// DXGI_FORMAT_B8G8R8A8_UNORM_SRGB。
const BGRA_SRGB: u32 = 0x5B;
/// DXGI_FORMAT_R10G10B10_XR_BIAS_A2_UNORM。
const XR_BIAS: u32 = 0x59;

/// 実機が拒むか、答えを測っていない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 説明の誤り (E_INVALIDARG)。
    Bad,
    /// 大きさが尽きる (E_OUTOFMEMORY)。
    TooBig,
    /// 測っていない組。
    Unmeasured(Unmeasured),
}

/// 答えを測っていない組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// バッファの旗。
    BufferFlags,
    /// テクスチャの旗。
    TextureFlags,
    /// 画素の単位の無い形のテクスチャ。
    VideoFormat,
    /// 一辺が 16385 より長いテクスチャ。
    HugeTexture,
    /// R9G9B9E5_SHAREDEXP のバッファの見え方。
    SharedExponent,
    /// 頂点の並び。
    LayoutElements,
}

/// 使い方・結び先・CPU の触り方の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Access {
    /// D3D11_USAGE。
    pub usage: u32,
    /// D3D11_BIND_FLAG。
    pub bind: u32,
    /// D3D11_CPU_ACCESS_FLAG。
    pub cpu: u32,
}

impl Access {
    /// 使い方と、結び先と CPU の触り方の組が合うか。
    ///
    /// # 契約
    /// - 拒む: D3D11_USAGE の外、合わない組は `None`
    /// - 後: DYNAMIC は書くだけで結び先が要り、描く先にはならない。STAGING は結び先が無く CPU が触る。IMMUTABLE は CPU が触らない。DEFAULT の CPU の触り方は資源の種類が決める @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_usage_pairs)
    #[must_use]
    pub const fn usage(self) -> Option<Usage> {
        let Access { usage, bind, cpu } = self;
        match usage {
            0 => Some(Usage::Default),
            1 if cpu == 0 && bind != 0 => Some(Usage::Immutable),
            2 if cpu == CPU_WRITE && bind != 0 && bind & (BIND_TARGET | BIND_DEPTH | BIND_UNORDERED | BIND_STREAM) == 0 => Some(Usage::Dynamic),
            3 if bind == 0 && cpu != 0 && cpu & !(CPU_WRITE | CPU_READ) == 0 => Some(Usage::Staging),
            _ => None,
        }
    }
}

/// DXGI_USAGE_SHADER_INPUT。
pub const USE_SHADER: u32 = 0x10;

/// DXGI_USAGE_RENDER_TARGET_OUTPUT。
pub const USE_TARGET: u32 = 0x20;

/// DXGI_USAGE_BACK_BUFFER。
const USE_BACK_BUFFER: u32 = 0x40;

/// DXGI_USAGE_SHARED。
pub const USE_SHARED: u32 = 0x80;

/// DXGI_USAGE_READ_ONLY。
const USE_READ_ONLY: u32 = 0x100;

/// DXGI_USAGE_DISCARD_ON_PRESENT。
const USE_DISCARD: u32 = 0x200;

/// DXGI_USAGE_UNORDERED_ACCESS。
pub const USE_UNORDERED: u32 = 0x400;

/// 使い道の語で決まる、D3D11_BIND_FLAG。共有の印は結び先を足さない。
///
/// # 契約
/// - 後: シェーダの入力・描く先・順番の無いアクセスの結び先の和 @test(tests::bindings_follow_the_usage_bits) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
#[must_use]
pub const fn usage_bind(usage: u32) -> u32 {
    let shader = if usage & USE_SHADER == 0 { 0 } else { BIND_SHADER };
    let target = if usage & USE_TARGET == 0 { 0 } else { BIND_TARGET };
    let unordered = if usage & USE_UNORDERED == 0 { 0 } else { BIND_UNORDERED };
    shader | target | unordered
}

/// DXGI_USAGE の語から決まる結び先の旗。
///
/// # 契約
/// - 拒む: BACK_BUFFER と DISCARD_ON_PRESENT は `Bad`、測っていない旗は `None`
/// - 後: シェーダの入力・描く先・順番の無いアクセスの結び先の和 @test(tests::surface_binds_add_up) @test(sake::guests dxgiwork::the_default_host_matches_windows)
#[must_use]
pub const fn surface_bind(usage: u32) -> Option<Result<u32, Refused>> {
    let known = USE_SHADER | USE_TARGET | USE_BACK_BUFFER | USE_SHARED | USE_READ_ONLY | USE_DISCARD | USE_UNORDERED;
    if usage & !known != 0 {
        return None;
    }
    if usage & (USE_BACK_BUFFER | USE_DISCARD) != 0 {
        return Some(Err(Refused::Bad));
    }
    Some(Ok(usage_bind(usage)))
}

#[cfg(test)]
mod tests;
