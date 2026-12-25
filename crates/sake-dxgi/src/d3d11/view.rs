//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView)。
//!
//! 受ける組と拒む組、説明を渡さないときの見え方は実機 (guest/d3d11make.golden・d3d11buffers.golden・d3d11lines.golden) の答え。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::ComObject;
use super::Kind as Child;
use super::create::{failed, words};
use sake_d3d11_core::describe::{DEPTH, Refused, SHADER, TARGET, UNORDERED, Unmeasured};
use super::resource::Resource;
use sake_d3d11_core::resource::{BIND_DEPTH, BIND_SHADER, BIND_TARGET, BIND_UNORDERED, MISC_CUBE, MISC_RAW, MISC_STRUCTURED, Shape};
use sake_d3d11_core::formats::support;
use sake_d3d11_core::unit::{family, serves, typeless, unit};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Face, Id, Kind, face, make, put, put_words};
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;

/// 見え方の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Role {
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
pub(crate) enum Dimension {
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub(super) const fn number(self, dimension: Dimension) -> Option<u32> {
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
    pub(super) fn dimension(self, number: u32) -> Option<Dimension> {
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
pub(crate) struct Range {
    /// 最初の段と段の数。
    #[save(1)]
    pub(crate) mips: (u32, u32),
    /// 最初の枚と枚の数 (3D のテクスチャの描く先は奥行き、バッファは要素)。
    #[save(2)]
    pub(crate) slices: (u32, u32),
}

/// 見え方。
#[derive(Debug, Save)]
pub(crate) struct View {
    /// 種類。
    #[save(1)]
    pub(crate) role: Role,
    /// 見る資源。
    #[save(2)]
    pub(crate) resource: Id,
    /// 形。
    #[save(3)]
    pub(crate) format: u32,
    /// 次元。
    #[save(4)]
    pub(crate) dimension: Dimension,
    /// 見える番。
    #[save(5)]
    pub(crate) range: Range,
    /// 深さの見え方・順番の無いバッファの見え方・旗を持つバッファの見え方の旗 (D3D11_DSV_FLAG・D3D11_BUFFER_UAV_FLAG・D3D11_BUFFEREX_SRV_FLAG)。
    #[save(6)]
    flags: u32,
}

/// `all` 個のうち、`first` 番から `count` 個 (全ビット 1 は残りの全て)。
///
/// # 契約
/// - 拒む: 0 個か、終わりが `all` を超えれば `None`
/// - 後: 最初の番号と、数え直した数 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_view_ranges)
///
/// 篩型で絞らない: 数はどの値でも (全ての語で定まる)
pub(super) const fn part(all: u32, first: u32, count: u32) -> Option<(u32, u32)> {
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
///
/// 篩型で絞らない: 数はどの値でも (全ての語で定まる)
fn cubes(array: u32, first: u32, count: u32) -> Option<(u32, u32)> {
    let rest = array.checked_sub(first)?;
    let count = if count == u32::MAX { rest.checked_div(6)? } else { count };
    part(array, first, count.checked_mul(6)?)
}

/// 資源 `resource` の、説明を渡さないときの次元。
///
/// # 契約
/// - 後: バッファは要素、3D は奥行き、標本が二つ以上なら標本の次元、シェーダから見る立方体は枚が 6 なら立方体で他はその並び、枚が二つ以上なら並び、他は一枚 @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
const fn natural(role: Role, resource: &Resource) -> Dimension {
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
/// - 拒む: 資源に合わない次元、資源の外の番は `None`
/// - 後: シェーダの見え方は段の範囲、他は一つの段。並びは枚の範囲 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (外は拒む)
fn range(role: Role, resource: &Resource, dimension: Dimension, asked: [u32; 4]) -> Option<Range> {
    let [a, b, c, d] = asked;
    let shader = role == Role::Shader;
    let sampled = matches!(dimension, Dimension::Sampled | Dimension::SampledArray);
    let mips = if sampled { (0, 1) } else { part(resource.mips, a, if shader { b } else { 1 })? };
    if resource.shape != dimension.shape() || (resource.samples > 1) != sampled {
        return None;
    }
    let slices = match dimension {
        Dimension::Elements | Dimension::Extended => return None,
        Dimension::Line | Dimension::Plane | Dimension::Sampled => (0, 1),
        Dimension::SampledArray => part(resource.array, a, b)?,
        Dimension::Lines | Dimension::Planes => if shader { part(resource.array, c, d)? } else { part(resource.array, b, c)? },
        Dimension::Volume if shader => (0, 1),
        Dimension::Volume => part(resource.at(mips.0, 0)?.level.size[2], b, c)?,
        Dimension::Cube | Dimension::Cubes if resource.misc & MISC_CUBE == 0 => return None,
        Dimension::Cube => part(resource.array, 0, 6)?,
        Dimension::Cubes => cubes(resource.array, c, d)?,
    };
    Some(Range { mips, slices })
}

/// バッファ `resource` の見え方の説明 `desc` を確かめる。
///
/// # 契約
/// - 前: `resource` はバッファ @caller
/// - 拒む: 実機の拒む組は E_INVALIDARG、R9G9B9E5_SHAREDEXP は `Unmeasured`
/// - 後: 説明を渡さないのは、構造の並びのバッファの全ての要素だけ。構造の並びは形 0 で、順番の無い見え方の旗は末尾に足すか数えるかのどちらかまで。生の見え方は R32_TYPELESS で 4 語の倍数から、他は型のある形。1 つ以上の要素がバッファに収まる @test(sake::guests d3d11buffers::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn elements(role: Role, id: Id, resource: &Resource, desc: Option<[u32; 6]>) -> Result<View, Refused> {
    let [size, .., stride] = resource.desc[..] else {
        return Err(Refused::Bad);
    };
    let structured = resource.misc & MISC_STRUCTURED != 0;
    let (format, dimension, first, count, flags) = match desc {
        None if structured => (0, Dimension::Elements, 0, size.checked_div(stride).unwrap_or(0), 0),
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
    Ok(View { role, resource: id, format, dimension, range: Range { mips: (0, 1), slices: (first, count) }, flags })
}

/// 見え方の説明 `desc` を確かめる。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`
/// - 後: 説明が無ければ資源の全体、形 0 は資源の形。型の無い資源は仲間の型のある形だけ (32 ビットの形の順番の無い見え方は R32 の形も)、他は同じ形だけを受ける @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn check(role: Role, id: Id, resource: &Resource, desc: Option<[u32; 6]>) -> Result<View, Refused> {
    let (bind, bits) = role.needs();
    if resource.format == AYUV {
        // 映像の形は、見る形を言わない見え方を作れない。言う見え方は測っていない。
        return Err(if desc.is_none() { Refused::Bad } else { Refused::Unmeasured(Unmeasured::VideoFormat) });
    }
    if resource.shape == Shape::Buffer {
        return elements(role, id, resource, desc);
    }
    // 深さの見え方の説明は、次元の後に旗がある。
    let [format, number, w0, w1, w2, w3] = desc.unwrap_or([0; 6]);
    let (flags, asked) = if role == Role::Depth { (w0, [w1, w2, w3, 0]) } else { (0, [w0, w1, w2, w3]) };
    let dimension = if desc.is_some() { role.dimension(number) } else { Some(natural(role, resource)) };
    let whole = dimension == Some(Dimension::SampledArray);
    let asked = if desc.is_some() { asked } else if whole { [0, u32::MAX, 0, 0] } else if role == Role::Shader { [0, u32::MAX, 0, u32::MAX] } else { [0, 0, u32::MAX, 0] };
    let format = if format == 0 { resource.format } else { format };
    let word = role == Role::Unordered && matches!(format, R32_FLOAT | R32_UINT | R32_SINT) && WORDS.contains(&resource.format);
    let cast = if typeless(resource.format) { word || (family(format) == resource.format && !typeless(format)) } else { format == resource.format };
    if resource.bind & bind == 0 || !cast || !serves(format, bits) || flags & !3 != 0 {
        return Err(Refused::Bad);
    }
    let dimension = dimension.ok_or(Refused::Bad)?;
    let range = range(role, resource, dimension, asked).ok_or(Refused::Bad)?;
    Ok(View { role, resource: id, format, dimension, range, flags })
}

impl View {
    /// GetDesc の書く語 (次元の使う語だけ)。
    ///
    /// # 契約
    /// - 後: 形・次元の番号・(深さなら旗)・段・枚の語 @test(sake::guests d3d11make::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    fn described(&self) -> Vec<u32> {
        let Range { mips: (mip, mips), slices: (slice, slices) } = self.range;
        let mut words = vec![self.format, self.role.number(self.dimension).unwrap_or(0)];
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
            Dimension::Cubes => words.extend([mip, mips, slice, slices.checked_div(6).unwrap_or(0)]),
            Dimension::Line | Dimension::Plane | Dimension::Volume | Dimension::Cube if shader => words.extend([mip, mips]),
            Dimension::Line | Dimension::Plane | Dimension::Cube => words.push(mip),
            Dimension::Lines | Dimension::Planes | Dimension::Volume => words.extend([mip, slice, slices]),
        }
        words
    }

    /// 語の並びとして見えるバッファ (構造の並びか、生の見え方) か。
    ///
    /// # 契約
    /// - 後: 要素の見え方で、形が 0 か生の旗があるときだけ真 @test(sake::guests d3d11clears::the_default_host_matches_windows)
    pub(super) fn words(&self) -> bool {
        self.dimension == Dimension::Elements && (self.format == 0 || self.flags & RAW_VIEW != 0)
    }

    /// 深さかステンシルを書かない見え方 (D3D11_DSV_READ_ONLY_DEPTH・READ_ONLY_STENCIL) か。
    ///
    /// # 契約
    /// - 後: 深さの見え方で、旗のどれかがあれば真 @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(super) const fn read_only(&self) -> bool {
        matches!(self.role, Role::Depth) && self.flags != 0
    }

    /// 同じ資源の重なる番を見るか。
    ///
    /// # 契約
    /// - 後: 資源が同じで、段と枚の範囲がどちらも重なるなら真 (3D のテクスチャのシェーダの見え方は奥行きの全て、バッファは範囲が離れていても重なる) @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
    pub(super) fn overlaps(&self, other: &View) -> bool {
        let meet = |(a, m): (u32, u32), (b, n): (u32, u32)| a < b.saturating_add(n) && b < a.saturating_add(m);
        let whole = matches!(self.dimension.shape(), Shape::Buffer | Shape::Volume);
        self.resource == other.resource && meet(self.range.mips, other.range.mips) && (whole || meet(self.range.slices, other.range.slices))
    }
}

impl Dxgi {
    /// 番号 `id` の見え方。
    pub(super) fn view_of(&self, id: Id) -> Option<&View> {
        let Kind::Child(Child::View(view)) = &self.object(id).ok()?.kind else {
            return None;
        };
        Some(view)
    }

    /// 面 `this` の、種類 `role` の見え方の番号。
    pub(super) fn view(&self, api: &'static str, this: u32, role: Role) -> Result<(Id, &View), End> {
        let id = self.id(api, this)?;
        self.view_of(id).filter(|view| view.role == role).map(|view| (id, view)).ok_or(unsupported(api, D3d11Case::NotView))
    }

    /// 面 `this` の、どの種類でもよい見え方。
    pub(super) fn any_view(&self, api: &'static str, this: u32) -> Result<&View, End> {
        self.view_of(self.id(api, this)?).ok_or(unsupported(api, D3d11Case::NotView))
    }
}

/// 見え方を作る。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら、装置の見せる参照と資源の内の参照を一つずつ持つ参照 1 の見え方で S_OK。NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL で受ける説明なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Role, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, role: Role, (this, resource, desc, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if resource.0 == 0 {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    let asked = match role {
        Role::Shader | Role::Depth => words::<6>(ctx, api, desc.get())?,
        Role::Target | Role::Unordered => words::<5>(ctx, api, desc.get())?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
    };
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    let view = match check(role, id, found, asked) {
        Ok(view) => view,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let made = make(ctx, Kind::Child(Child::View(view)), vec![device], vec![id])?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreateShaderResourceView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_shader_resource_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateShaderResourceView", Role::Shader, args)
}

/// ID3D11Device::CreateRenderTargetView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateRenderTargetView", Role::Target, args)
}

/// ID3D11Device::CreateDepthStencilView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateDepthStencilView", Role::Depth, args)
}

/// ID3D11Device::CreateUnorderedAccessView。
///
/// # 契約
/// - 拒む: 装置と資源でない、測っていない組、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 の見え方で S_OK、誤った説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_unordered_access_view(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateUnorderedAccessView", Role::Unordered, args)
}

/// ID3D11View::GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 見る資源の主な面を書き、参照を一つ増やす @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11View::GetResource";
    let id = ctx.dll().id(API, this.0)?;
    let resource = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.resource;
    ctx.dll_mut().retain(resource)?;
    let addr = face(ctx, resource, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 見え方の GetDesc。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先なら `End`
/// - 後: 形・次元・番の範囲の、次元の使う語だけを書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn view_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11View::GetDesc";
    let id = ctx.dll().id(API, this.0)?;
    let words = ctx.dll().view_of(id).ok_or(unsupported(API, D3d11Case::NotView))?.described();
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}
