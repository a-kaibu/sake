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

/// `all` 個のうち、`first` 番から `count` 個 (全ビット 1 は残りの全て)。
///
/// # 契約
/// - 拒む: 0 個か、終わりが `all` を超えれば `None`
/// - 後: 最初の番号と、数え直した数 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_view_ranges)
#[must_use]
pub const fn part(all: u32, Wanted { first, count }: Wanted) -> Option<(u32, u32)> {
    let Some(rest) = all.checked_sub(first) else {
        return None;
    };
    let count = if count == u32::MAX { rest } else { count };
    if count == 0 || count > rest { None } else { Some((first, count)) }
}

/// 2D の `array` 枚の立方体の並び: `first` 枚目から `count` 個の立方体の枚の範囲。
///
/// # 契約
/// - 拒む: 0 個か、終わりが `array` を超えれば `None`
/// - 後: 最初の枚と枚の数 (6 の倍数) @test(sake::guests d3d11make::the_default_host_matches_windows)
fn cubes(array: u32, first: u32, count: u32) -> Option<(u32, u32)> {
    let rest = array.checked_sub(first)?;
    let count = if count == u32::MAX { rest.checked_div(6)? } else { count };
    part(array, Wanted { first, count: count.checked_mul(6)? })
}

/// 資源 `resource` の、説明を渡さないときの次元。
///
/// # 契約
/// - 後: バッファは要素、3D は奥行き、標本が二つ以上なら標本の次元、シェーダから見る立方体は枚が 6 なら立方体で他はその並び、枚が二つ以上なら並び、他は一枚 @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
const fn natural<M>(role: Role, resource: &Resource<M>) -> Dimension {
    match resource.shape {
        Shape::Buffer => Dimension::Elements,
        Shape::Line if resource.array > 1 => Dimension::Lines,
        Shape::Line => Dimension::Line,
        Shape::Volume => Dimension::Volume,
        Shape::Plane if resource.samples > 1 && resource.array > 1 => Dimension::SampledArray,
        Shape::Plane if resource.samples > 1 => Dimension::Sampled,
        Shape::Plane if matches!(role, Role::Shader) && resource.misc & MISC_CUBE != 0 => if resource.array == 6 { Dimension::Cube } else { Dimension::Cubes },
        Shape::Plane if resource.array > 1 => Dimension::Planes,
        Shape::Plane => Dimension::Plane,
    }
}

/// 次元 `dimension` の説明の四つの語 `asked` から、見える番の範囲を決める。
///
/// # 契約
/// - 拒む: 資源に合わない次元、資源の外の番は `None`。標本が二つ以上の資源は標本の次元だけ (標本の次元は標本が一つの資源も見られる) @test(sake::guests d3d11planes::the_default_host_matches_windows)
/// - 後: シェーダの見え方は段の範囲、他は一つの段。並びは枚の範囲 @test(sake::guests d3d11make::the_default_host_matches_windows)
fn range<M>(role: Role, resource: &Resource<M>, dimension: Dimension, asked: [u32; 4]) -> Option<Range> {
    let [a, b, c, d] = asked;
    let shader = role == Role::Shader;
    let sampled = matches!(dimension, Dimension::Sampled | Dimension::SampledArray);
    let mips = if sampled { (0, 1) } else { part(resource.mips, Wanted { first: a, count: if shader { b } else { 1 } })? };
    // 標本の次元は標本が一つの資源も見られるが、他の次元は標本が二つ以上の資源を見られない。
    if resource.shape != dimension.shape() || (resource.samples > 1 && !sampled) {
        return None;
    }
    let slices = match dimension {
        Dimension::Elements | Dimension::Extended => return None,
        Dimension::Line | Dimension::Plane | Dimension::Sampled => (0, 1),
        Dimension::SampledArray => part(resource.array, Wanted { first: a, count: b })?,
        Dimension::Lines | Dimension::Planes => if shader { part(resource.array, Wanted { first: c, count: d })? } else { part(resource.array, Wanted { first: b, count: c })? },
        Dimension::Volume if shader => (0, 1),
        Dimension::Volume => part(resource.at(Subresource { level: mips.0, slice: 0 })?.level.size[2], Wanted { first: b, count: c })?,
        Dimension::Cube | Dimension::Cubes if resource.misc & MISC_CUBE == 0 => return None,
        Dimension::Cube => part(resource.array, Wanted { first: 0, count: 6 })?,
        Dimension::Cubes => cubes(resource.array, c, d)?,
    };
    Some(Range { mips, slices })
}

/// バッファ `resource` の見え方の説明 `desc` を確かめる。
///
/// # 契約
/// - 前: `resource` はバッファ @caller
/// - 拒む: 実機の拒む組は `Bad`、R9G9B9E5_SHAREDEXP は `Unmeasured`
/// - 後: 説明を渡さないのは、構造の並びのバッファの全ての要素だけ。構造の並びは形 0 で、順番の無い見え方の旗は末尾に足すか数えるかのどちらかまで。生の見え方は R32_TYPELESS で 4 語の倍数から、他は型のある形。1 つ以上の要素がバッファに収まる @test(sake::guests d3d11buffers::the_default_host_matches_windows)
fn elements<R, M>(role: Role, id: R, resource: &Resource<M>, desc: Option<[u32; 6]>) -> Result<View<R>, Refused> {
    let [size, .., stride] = resource.desc[..] else {
        return Err(Refused::Bad);
    };
    let structured = resource.misc & MISC_STRUCTURED != 0;
    let (format, dimension, first, count, flags) = match desc {
        None if structured => (0, Dimension::Elements, 0, size.checked_div(stride).absent(Absent::DividedByZero, 0), 0),
        None => return Err(Refused::Bad),
        Some([format, number, first, count, flags, _]) => (format, role.dimension(number).ok_or(Refused::Bad)?, first, count, flags),
    };
    let flags = if role == Role::Unordered || dimension == Dimension::Extended { flags } else { 0 };
    let raw = flags & RAW_VIEW != 0;
    let bytes = if structured {
        (format == 0 && !raw && (role != Role::Unordered || flags & COUNTED != COUNTED)).then_some(stride)
    } else if raw {
        let apt = resource.misc & MISC_RAW != 0 && format == R32_TYPELESS && first.is_multiple_of(4) && (role == Role::Shader || flags == RAW_VIEW);
        apt.then_some(4)
    } else {
        let apt = format != 0 && support(format) & BUFFER != 0 && (role != Role::Unordered || (flags == 0 && support(format) & UNORDERED != 0));
        apt.then(|| unit(format)).flatten().map(|unit| unit.bytes)
    };
    let (Some(bytes), Dimension::Elements | Dimension::Extended) = (bytes, dimension) else {
        return Err(Refused::Bad);
    };
    let fits = first.checked_add(count).and_then(|end| end.checked_mul(bytes)).is_some_and(|end| end <= size);
    if resource.bind & role.needs().0 == 0 || count == 0 || !fits {
        return Err(Refused::Bad);
    }
    if format == SHARED_EXPONENT {
        return Err(Refused::Unmeasured(Unmeasured::SharedExponent));
    }
    Ok(View { role, resource: id, format, dimension, range: Range { mips: (0, 1), slices: (first, count) }, flags, count: 0 })
}

/// 版1の見え方の説明 (D3D11_SHADER_RESOURCE_VIEW_DESC1・D3D11_RENDER_TARGET_VIEW_DESC1・D3D11_UNORDERED_ACCESS_VIEW_DESC1) を、版0の語と面の番号に分ける。
///
/// # 契約
/// - 後: 版0の語は先頭の 6 語 (描く先と順番の無い見え方は 5 語と 0)。面の番号は 2D の一枚と枚の並びの次元の語で、他の次元は 0 @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(tests::the_plane_is_the_word_after_the_older_ones)
#[must_use]
pub fn split(role: Role, desc: [u32; 7]) -> ([u32; 6], u32) {
    let [format, number, w0, w1, w2, w3, w4] = desc;
    let plane = match (role, role.dimension(number)) {
        (Role::Shader, Some(Dimension::Plane)) => w2,
        (Role::Shader, Some(Dimension::Planes)) => w4,
        (Role::Target | Role::Unordered, Some(Dimension::Plane)) => w1,
        (Role::Target | Role::Unordered, Some(Dimension::Planes)) => w3,
        _ => 0,
    };
    let older = if matches!(role, Role::Target | Role::Unordered) { [format, number, w0, w1, w2, 0] } else { [format, number, w0, w1, w2, w3] };
    (older, plane)
}

/// D3D10 の作成の説明の語を、[`check`] の取る語にする (深さには旗の語が無いので 0 を挟み、描く先は 5 語目の後が 0)。
///
/// # 契約
/// - 拒む: 10.0 の装置の立方体の並び (測っていない) は `Unmeasured`、D3D10 に無い次元は `Bad`
/// - 後: 深さは旗 0 の 6 語 @test(tests::direct3d_10_descriptions_become_direct3d_11_ones) @test(sake::guests d3d10view::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn ten_desc(role: Role, desc: [u32; 6], profile: Profile) -> Result<[u32; 6], Refused> {
    let [format, number, w0, w1, w2, w3] = desc;
    match role.dimension(number) {
        Some(Dimension::Extended) => return Err(Refused::Bad),
        Some(Dimension::Cubes) if matches!(profile, Profile::Ten) => return Err(Refused::Unmeasured(Unmeasured::TextureFlags)),
        _ => {}
    }
    Ok(match role {
        Role::Depth => [format, number, 0, w0, w1, w2],
        Role::Shader | Role::Target | Role::Unordered => [format, number, w0, w1, w2, w3],
    })
}

/// 見え方の説明 `desc` を確かめる。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`
/// - 後: 説明が無ければ資源の全体、形 0 は資源の形。型の無い資源は仲間の型のある形だけ (32 ビットの形の順番の無い見え方は R32 の形も)、他は同じ形だけを受ける @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn check<R, M>(role: Role, id: R, resource: &Resource<M>, desc: Option<[u32; 6]>) -> Result<View<R>, Refused> {
    let (bind, bits) = role.needs();
    if resource.format == AYUV {
        // 映像の形は、見る形を言わない見え方を作れない。言う見え方は測っていない。
        return Err(if desc.is_none() { Refused::Bad } else { Refused::Unmeasured(Unmeasured::VideoFormat) });
    }
    if resource.shape == Shape::Buffer {
        return elements(role, id, resource, desc);
    }
    // 深さの見え方の説明は、次元の後に旗がある。
    let [format, number, w0, w1, w2, w3] = desc.absent(Absent::Omitted, [0; 6]);
    let (flags, asked) = if role == Role::Depth { (w0, [w1, w2, w3, 0]) } else { (0, [w0, w1, w2, w3]) };
    let dimension = if desc.is_some() { role.dimension(number) } else { Some(natural(role, resource)) };
    let whole = dimension == Some(Dimension::SampledArray);
    let asked = if desc.is_some() { asked } else if whole { [0, u32::MAX, 0, 0] } else if role == Role::Shader { [0, u32::MAX, 0, u32::MAX] } else { [0, 0, u32::MAX, 0] };
    let format = if format == 0 { resource.format } else { format };
    let word = role == Role::Unordered && matches!(format, R32_FLOAT | R32_UINT | R32_SINT) && WORDS.contains(&resource.format);
    let cast = if typeless(resource.format) { word || (family(format) == resource.format && !typeless(format)) } else { format == resource.format };
    if resource.bind & bind == 0 || !cast || !serves(format, Uses(bits)) || flags & !3 != 0 {
        return Err(Refused::Bad);
    }
    let dimension = dimension.ok_or(Refused::Bad)?;
    let range = range(role, resource, dimension, asked).ok_or(Refused::Bad)?;
    Ok(View { role, resource: id, format, dimension, range, flags, count: 0 })
}

impl<R: PartialEq> View<R> {
    /// GetDesc の書く語 (次元の使う語だけ)。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: 形・次元の番号・(深さなら旗)・段・枚の語 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub fn described(&self) -> Option<Vec<u32>> {
        let Range { mips: (mip, mips), slices: (slice, slices) } = self.range;
        let mut words = vec![self.format, self.role.number(self.dimension)?];
        if self.role == Role::Depth {
            words.push(self.flags);
        }
        let shader = self.role == Role::Shader;
        match self.dimension {
            Dimension::Sampled => {}
            Dimension::SampledArray => words.extend([slice, slices]),
            Dimension::Elements if self.role != Role::Unordered => words.extend([slice, slices]),
            Dimension::Elements | Dimension::Extended => words.extend([slice, slices, self.flags]),
            Dimension::Lines | Dimension::Planes if shader => words.extend([mip, mips, slice, slices]),
            Dimension::Cubes => words.extend([mip, mips, slice, slices / 6]),
            Dimension::Line | Dimension::Plane | Dimension::Volume | Dimension::Cube if shader => words.extend([mip, mips]),
            Dimension::Line | Dimension::Plane | Dimension::Cube => words.push(mip),
            Dimension::Lines | Dimension::Planes | Dimension::Volume => words.extend([mip, slice, slices]),
        }
        Some(words)
    }

    /// D3D10 の面の GetDesc の書く語: 深さの説明には旗が無い。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: [`View::described`] の語から、深さなら旗を除く @test(sake::guests d3d10view::the_default_host_matches_windows) @test(tests::the_direct3d_10_depth_description_has_no_flags)
    #[must_use]
    pub fn described_ten(&self) -> Option<Vec<u32>> {
        let mut words = self.described()?;
        if self.role == Role::Depth && words.len() > 2 {
            words.remove(2);
        }
        Some(words)
    }

    /// 見る資源が構造の並びでない (`structured` でない) 見え方が、D3D10 の面に答えるか。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方、BUFFEREX の次元、旗のある深さ、構造の並びは答えない @test(sake::guests d3d10view::the_default_host_matches_windows) @test(tests::only_direct3d_10_views_answer_direct3d_10)
    #[must_use]
    pub const fn legacy(&self, structured: bool) -> bool {
        !structured && !matches!(self.role, Role::Unordered) && !matches!(self.dimension, Dimension::Extended) && !self.read_only()
    }

    /// 版1の GetDesc1 の書く語 (版0の語の後に、2D のシェーダと描く先の見え方は面の番号 0)。
    ///
    /// # 契約
    /// - 拒む: 種類に無い次元なら `None`
    /// - 後: [`View::described`] の語と、一枚か枚の並びなら面の番号 @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(tests::the_later_description_adds_the_plane)
    #[must_use]
    pub fn described_later(&self) -> Option<Vec<u32>> {
        let mut words = self.described()?;
        if matches!(self.dimension, Dimension::Plane | Dimension::Planes) {
            words.push(0);
        }
        Some(words)
    }

    /// 深さの見え方・順番の無いバッファの見え方・旗を持つバッファの見え方の旗。
    ///
    /// # 契約
    /// - 後: 作った時の旗 @test(sake::guests d3d11compute::the_default_host_matches_windows)
    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// 追記か数えの旗の付いた順番の無い見え方か。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方で、旗のどちらかがあるときだけ真 @test(sake::guests d3d11append::the_default_host_matches_windows)
    #[must_use]
    pub fn counted(&self) -> bool {
        self.role == Role::Unordered && self.flags & COUNTED != 0
    }

    /// 語の並びとして見えるバッファ (構造の並びか、生の見え方) か。
    ///
    /// # 契約
    /// - 後: 要素の見え方で、形が 0 か生の旗があるときだけ真 @test(sake::guests d3d11clears::the_default_host_matches_windows)
    #[must_use]
    pub fn words(&self) -> bool {
        self.dimension == Dimension::Elements && (self.format == 0 || self.flags & RAW_VIEW != 0)
    }

    /// 深さかステンシルを書かない見え方 (D3D11_DSV_READ_ONLY_DEPTH・READ_ONLY_STENCIL) か。
    ///
    /// # 契約
    /// - 後: 深さの見え方で、旗のどれかがあれば真 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub const fn read_only(&self) -> bool {
        matches!(self.role, Role::Depth) && self.flags != 0
    }

    /// 同じ資源の重なる番を見るか。
    ///
    /// # 契約
    /// - 後: 資源が同じで、段と枚の範囲がどちらも重なるなら真 (3D のテクスチャのシェーダの見え方は奥行きの全て、バッファは範囲が離れていても重なる) @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        let meet = |(a, m): (u32, u32), (b, n): (u32, u32)| a < b.saturating_add(n) && b < a.saturating_add(m);
        let whole = matches!(self.dimension.shape(), Shape::Buffer | Shape::Volume);
        self.resource == other.resource && meet(self.range.mips, other.range.mips) && (whole || meet(self.range.slices, other.range.slices))
    }
}

#[cfg(test)]
mod tests;
