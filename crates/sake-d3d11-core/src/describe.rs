//! 資源の説明 (D3D11_BUFFER_DESC・D3D11_TEXTURE1D_DESC・D3D11_TEXTURE2D_DESC・D3D11_TEXTURE3D_DESC) の確かめ方。
//!
//! 受ける組と拒む組は実機 (guest/d3d11make.golden) の答え。

use crate::unit::Uses;
use sake_ordered::BTreeMap;
use super::formats::{quality, samples as table, support};
use super::layout::{Chain, Level, layout};
use super::resource::{BIND_CONSTANT, BIND_DEPTH, BIND_INDEX, BIND_SHADER, BIND_STREAM, BIND_TARGET, BIND_UNORDERED, BIND_VERTEX, CPU_READ, CPU_WRITE, MISC_CLAMP, MISC_CUBE, MISC_INDIRECT, MISC_MIPS, MISC_RAW, MISC_STRUCTURED, NORMAL, Resource, Shape, Usage};
use super::unit::{Block, Unit, serves, unit};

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
    ///
    /// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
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

/// D3D11_BUFFER_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない旗は `Unmeasured`
/// - 後: 定数のバッファは 16 の倍数だけの大きさで他の結び先と組まない。構造の歩幅は STRUCTURED のときだけ残る @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn buffer(desc: [u32; 6]) -> Result<Resource<()>, Refused> {
    let [size, usage, bind, cpu, misc, stride] = desc;
    let usage = Access { usage, bind, cpu }.usage().ok_or(Refused::Bad)?;
    if bind & !(0x4FF) != 0 || misc & !(MISC_INDIRECT | MISC_RAW | MISC_STRUCTURED) != 0 {
        return Err(Refused::Unmeasured(Unmeasured::BufferFlags));
    }
    let structured = misc & MISC_STRUCTURED != 0;
    let views = bind & (BIND_SHADER | BIND_UNORDERED) != 0;
    let odd = size == 0
        || bind & BIND_DEPTH != 0
        || (bind & BIND_CONSTANT != 0 && (bind != BIND_CONSTANT || !size.is_multiple_of(16)))
        || (usage == Usage::Default && cpu != 0)
        || (structured && (stride == 0 || !stride.is_multiple_of(4) || stride > 2048 || !size.is_multiple_of(stride) || misc & MISC_RAW != 0))
        || (misc & MISC_RAW != 0 && !views);
    if odd {
        return Err(Refused::Bad);
    }
    let stride = if structured { stride } else { 0 };
    let unit = Unit { bytes: 1, block: Block::Texel };
    let level = Level { offset: 0, row: size, slice: size, size: [size, 1, 1] };
    Ok(Resource {
        shape: Shape::Buffer, desc: vec![size, desc[1], bind, cpu, misc, stride], format: 0, unit, mips: 1, array: 1, samples: 1,
        usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels: vec![level], memory: (),
        layout: 0,
        opened: BTreeMap::new(),
    })
}

/// 寸法 `size` の段の数。0 は 1x1x1 までの全ての段。
///
/// # 契約
/// - 拒む: 全ての段より多ければ `None`
/// - 後: 0 なら一番長い辺を 1 になるまで半分にした数、他は渡した数 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_mip_counts)
///
/// 篩型で絞らない: 寸法と数はどの値でも (全ての語で定まる)
#[must_use]
pub const fn mips(size: [u32; 3], asked: u32) -> Option<u32> {
    let [width, height, depth] = size;
    let whole = 32u32.saturating_sub((width | height | depth).leading_zeros());
    match asked {
        0 => Some(whole),
        asked if asked <= whole => Some(asked),
        _ => None,
    }
}

/// テクスチャの説明の、どの次元にも共通の欄。
#[derive(Clone, Copy, Debug)]
struct Texels {
    /// 幅・高さ・奥行き。
    size: [u32; 3],
    /// 段の数。
    mips: u32,
    /// 枚の数。
    array: u32,
    /// DXGI_FORMAT。
    format: u32,
    /// 標本の数。
    samples: u32,
    /// 使い方。
    access: Access,
    /// その他の旗。
    misc: u32,
}

/// 結び先 `bind` を形 `format` が受けるか。
///
/// # 契約
/// - 後: どの結び先にも、形の使い道の旗がある。旗が無くても、B8G8R8X8_TYPELESS と 2D の sRGB の二つの形は順番の無い見え方の、2D の R10G10B10_XR_BIAS_A2 は深さの他の全ての結び先を受ける @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と番号はどの値でも (表を引くだけ)
fn bound(shape: Shape, format: u32, bind: u32) -> bool {
    let spare = match (shape, format) {
        (_, BGRX_TYPELESS) | (Shape::Plane, RGBA_SRGB | BGRA_SRGB) => BIND_UNORDERED,
        (Shape::Plane, XR_BIAS) => BIND_SHADER | BIND_TARGET | BIND_UNORDERED,
        _ => 0,
    };
    [(BIND_SHADER, SHADER), (BIND_TARGET, TARGET), (BIND_DEPTH, DEPTH), (BIND_UNORDERED, UNORDERED)]
        .iter()
        .all(|(flag, bits)| bind & flag == 0 || serves(format, Uses(*bits)) || spare & flag != 0)
}

/// 共通の欄を確かめ、資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 段の数を数え直した資源 (中身は空) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn texture(shape: Shape, texels: Texels, room: u32) -> Result<Resource<()>, Refused> {
    let Texels { size, mips: asked, array, format, samples, access, misc } = texels;
    if support(format) & room == 0 {
        return Err(Refused::Bad);
    }
    let unit = unit(format).ok_or(Refused::Unmeasured(Unmeasured::VideoFormat))?;
    let usage = access.usage().ok_or(Refused::Bad)?;
    let Access { bind, cpu, .. } = access;
    let count = mips(size, asked).ok_or(Refused::Bad)?;
    let [width, height, _] = size;
    let [wide, high] = unit.block.edges();
    let known = BIND_SHADER | BIND_TARGET | BIND_DEPTH | BIND_UNORDERED;
    let odd = size.contains(&0)
        || array == 0
        || bind & (BIND_VERTEX | BIND_INDEX | BIND_CONSTANT | BIND_STREAM) != 0
        || (bind & BIND_DEPTH != 0 && bind & (BIND_TARGET | BIND_UNORDERED) != 0)
        || !bound(shape, format, bind)
        || !width.is_multiple_of(wide)
        || !height.is_multiple_of(high)
        || (usage == Usage::Dynamic && (count != 1 || array != 1))
        || (samples > 1 && (count != 1 || usage != Usage::Default || cpu != 0));
    if odd {
        return Err(Refused::Bad);
    }
    if bind & !known != 0 || cpu & !(CPU_WRITE | CPU_READ) != 0 || misc & !(MISC_MIPS | MISC_CUBE | MISC_CLAMP) != 0 {
        return Err(Refused::Unmeasured(Unmeasured::TextureFlags));
    }
    if misc & MISC_MIPS != 0 && (bind & (BIND_TARGET | BIND_SHADER) != BIND_TARGET | BIND_SHADER || !serves(format, Uses(TARGET))) {
        return Err(Refused::Bad);
    }
    let (levels, _) = layout(unit, Chain { size, mips: count, array }).ok_or(Refused::TooBig)?;
    Ok(Resource { shape, desc: Vec::new(), format, unit, mips: count, array, samples, usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels, memory: (), layout: 0, opened: BTreeMap::new() })
}

/// D3D11_TEXTURE1D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 幅は 16384、枚は 2048 まで。立方体にはならない @test(sake::guests d3d11lines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn linear(desc: [u32; 8]) -> Result<Resource<()>, Refused> {
    let [width, asked, array, format, usage, bind, cpu, misc] = desc;
    if width >= LONGEST || array > MOST_SLICES || misc & MISC_CUBE != 0 {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, 1, 1], mips: asked, array, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Line, texels, TEXTURE_1D)?;
    Ok(Resource { desc: vec![width, made.mips, array, format, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 立方体は正方形で枚が 6 の倍数、標本の数は形が受けて質が 0 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn plane(desc: [u32; 11]) -> Result<Resource<()>, Refused> {
    let [width, height, asked, array, format, samples, grade, usage, bind, cpu, misc] = desc;
    if width > LONGEST || height > LONGEST {
        return Err(Refused::Unmeasured(Unmeasured::HugeTexture));
    }
    let cube = misc & MISC_CUBE != 0 && (width != height || !array.is_multiple_of(6));
    let sampled = samples.is_power_of_two() && samples <= 16 && quality(table(format), samples).is_ok_and(|levels| grade < levels);
    if cube || !sampled || array > MOST_SLICES {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, height, 1], mips: asked, array, format, samples, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Plane, texels, TEXTURE_2D)?;
    Ok(Resource { desc: vec![width, height, made.mips, array, format, samples, grade, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC1 (版0の語の後に並べ方) から資源を組む。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`。他は [`plane`] と同じ
/// - 後: CPU から触る使い方と書き換えない使い方は、並べ方をどの値でも受けて覚える @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(tests::a_default_texture_takes_no_layout)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn plane1(desc: [u32; 12]) -> Result<Resource<()>, Refused> {
    let [a, b, c, d, e, f, g, h, i, j, k, layout] = desc;
    laid(plane([a, b, c, d, e, f, g, h, i, j, k])?, layout)
}

/// D3D11_TEXTURE3D_DESC1 (版0の語の後に並べ方) から資源を組む。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`。他は [`volume`] と同じ
/// - 後: CPU から触る使い方と書き換えない使い方は、並べ方をどの値でも受けて覚える @test(sake::guests d3d11planes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn volume1(desc: [u32; 10]) -> Result<Resource<()>, Refused> {
    let [a, b, c, d, e, f, g, h, i, layout] = desc;
    laid(volume([a, b, c, d, e, f, g, h, i])?, layout)
}

/// 並べ方 `layout` を付ける。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`
/// - 後: 並べ方だけを変えた資源 @test(tests::a_default_texture_takes_no_layout)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn laid(made: Resource<()>, layout: u32) -> Result<Resource<()>, Refused> {
    if made.usage == Usage::Default && layout != 0 {
        return Err(Refused::Bad);
    }
    Ok(Resource { layout, ..made })
}

/// D3D11_TEXTURE3D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 深さの面にはならず、一辺は 2048 まで @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn volume(desc: [u32; 9]) -> Result<Resource<()>, Refused> {
    let [width, height, depth, asked, format, usage, bind, cpu, misc] = desc;
    if [width, height, depth].iter().any(|edge| *edge > DEEPEST) || bind & BIND_DEPTH != 0 || misc & MISC_CUBE != 0 {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, height, depth], mips: asked, array: 1, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Volume, texels, TEXTURE_3D)?;
    Ok(Resource { desc: vec![width, height, depth, made.mips, format, usage, bind, cpu, misc], ..made })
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
