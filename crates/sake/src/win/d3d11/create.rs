//! 資源を作る方法 (CreateBuffer・CreateTexture1D・CreateTexture2D・CreateTexture3D) と、説明の確かめ方。
//!
//! 受ける組と拒む組は実機 (guest/d3d11make.golden) の答え。

use super::Kind as Child;
use super::resource::{BIND_CONSTANT, BIND_DEPTH, BIND_INDEX, BIND_SHADER, BIND_STREAM, BIND_TARGET, BIND_UNORDERED, BIND_VERTEX, CPU_READ, CPU_WRITE, MISC_CLAMP, MISC_CUBE, MISC_INDIRECT, MISC_MIPS, MISC_RAW, MISC_STRUCTURED, NORMAL, Resource, Shape, Usage};
use super::store::{Memory, layout};
use super::unit::{Block, Unit, serves, unit};
use super::formats::{quality, samples as table, support};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::needs;
use crate::win::dxgi::object::{Id, Kind, make, put};
use crate::win::dxgi::{Dxgi, E_INVALIDARG, E_OUTOFMEMORY, S_FALSE};
use crate::win::ole32::com::S_OK;
use crate::win::shading::contents::Contents;

/// D3D11_FORMAT_SUPPORT_TEXTURE1D。
const TEXTURE_1D: u32 = 0x10;
/// D3D11_FORMAT_SUPPORT_TEXTURE2D。
const TEXTURE_2D: u32 = 0x20;
/// D3D11_FORMAT_SUPPORT_TEXTURE3D。
const TEXTURE_3D: u32 = 0x40;
/// D3D11_FORMAT_SUPPORT_SHADER_LOAD と SHADER_SAMPLE。
pub(super) const SHADER: u32 = 0x300;
/// D3D11_FORMAT_SUPPORT_MIP_AUTOGEN。
const AUTOGEN: u32 = 0x2000;
/// D3D11_FORMAT_SUPPORT_RENDER_TARGET。
pub(super) const TARGET: u32 = 0x4000;
/// D3D11_FORMAT_SUPPORT_DEPTH_STENCIL。
pub(super) const DEPTH: u32 = 0x1_0000;
/// D3D11_FORMAT_SUPPORT_TYPED_UNORDERED_ACCESS_VIEW。
pub(super) const UNORDERED: u32 = 0x200_0000;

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

/// 資源を作れない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Refused {
    /// 実機の拒む答え (HRESULT)。
    Answer(u32),
    /// 測っていない組。
    Unmeasured(D3d11Case),
}

/// 説明の誤り (E_INVALIDARG)。
pub(super) const BAD: Refused = Refused::Answer(E_INVALIDARG);

impl Refused {
    /// 方法 `api` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない組は `End`
    /// - 後: 拒む答え
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, &str) -> Result<u32, End>)]
    pub(in crate::win) fn code(self, api: &'static str) -> Result<u32, End> {
        match self {
            Refused::Answer(code) => Ok(code),
            Refused::Unmeasured(case) => Err(unsupported(api, case)),
        }
    }
}

/// 使い方・結び先・CPU の触り方の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Access {
    /// D3D11_USAGE。
    pub(super) usage: u32,
    /// D3D11_BIND_FLAG。
    pub(super) bind: u32,
    /// D3D11_CPU_ACCESS_FLAG。
    pub(super) cpu: u32,
}

impl Access {
    /// 使い方と、結び先と CPU の触り方の組が合うか。
    ///
    /// # 契約
    /// - 拒む: D3D11_USAGE の外、合わない組は `None`
    /// - 後: DYNAMIC は書くだけで結び先が要り、描く先にはならない。STAGING は結び先が無く CPU が触る。IMMUTABLE は CPU が触らない。DEFAULT の CPU の触り方は資源の種類が決める @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_usage_pairs)
    ///
    /// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(Self) -> Option<Usage>)]
    pub(super) const fn usage(self) -> Option<Usage> {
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
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない旗は `Unmeasured`
/// - 後: 定数のバッファは 16 の倍数だけの大きさで他の結び先と組まない。構造の歩幅は STRUCTURED のときだけ残る @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Resource, Refused>)]
fn buffer(desc: [u32; 6]) -> Result<Resource, Refused> {
    let [size, usage, bind, cpu, misc, stride] = desc;
    let usage = Access { usage, bind, cpu }.usage().ok_or(BAD)?;
    if bind & !(0x4FF) != 0 || misc & !(MISC_INDIRECT | MISC_RAW | MISC_STRUCTURED) != 0 {
        return Err(Refused::Unmeasured(D3d11Case::BufferFlags));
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
        return Err(BAD);
    }
    let stride = if structured { stride } else { 0 };
    let unit = Unit { bytes: 1, block: Block::Texel };
    let level = super::store::Level { offset: 0, row: size, slice: size, size: [size, 1, 1] };
    Ok(Resource {
        shape: Shape::Buffer, desc: vec![size, desc[1], bind, cpu, misc, stride], format: 0, unit, mips: 1, array: 1, samples: 1,
        usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels: vec![level], memory: Memory::Host(Contents::default()),
    })
}

/// 寸法 `size` の段の数。0 は 1x1x1 までの全ての段。
///
/// # 契約
/// - 拒む: 全ての段より多ければ `None`
/// - 後: 0 なら一番長い辺を 1 になるまで半分にした数、他は渡した数 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_mip_counts)
///
/// 篩型で絞らない: 寸法と数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; _], u32) -> Option<u32>)]
pub(super) const fn mips(size: [u32; 3], asked: u32) -> Option<u32> {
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
#[flux_rs::spec(fn(Shape, u32, u32) -> bool)]
fn bound(shape: Shape, format: u32, bind: u32) -> bool {
    let spare = match (shape, format) {
        (_, BGRX_TYPELESS) | (Shape::Plane, RGBA_SRGB | BGRA_SRGB) => BIND_UNORDERED,
        (Shape::Plane, XR_BIAS) => BIND_SHADER | BIND_TARGET | BIND_UNORDERED,
        _ => 0,
    };
    [(BIND_SHADER, SHADER), (BIND_TARGET, TARGET), (BIND_DEPTH, DEPTH), (BIND_UNORDERED, UNORDERED)]
        .iter()
        .all(|(flag, bits)| bind & flag == 0 || serves(format, *bits) || spare & flag != 0)
}

/// 共通の欄を確かめ、資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 段の数を数え直した資源 (中身は空) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn(Shape, Texels, u32) -> Result<Resource, Refused>)]
fn texture(shape: Shape, texels: Texels, room: u32) -> Result<Resource, Refused> {
    let Texels { size, mips: asked, array, format, samples, access, misc } = texels;
    if support(format) & room == 0 {
        return Err(BAD);
    }
    let unit = unit(format).ok_or(Refused::Unmeasured(D3d11Case::VideoFormat))?;
    let usage = access.usage().ok_or(BAD)?;
    let Access { bind, cpu, .. } = access;
    let count = mips(size, asked).ok_or(BAD)?;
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
        return Err(BAD);
    }
    if bind & !known != 0 || cpu & !(CPU_WRITE | CPU_READ) != 0 || misc & !(MISC_MIPS | MISC_CUBE | MISC_CLAMP) != 0 {
        return Err(Refused::Unmeasured(D3d11Case::TextureFlags));
    }
    if misc & MISC_MIPS != 0 && (bind & (BIND_TARGET | BIND_SHADER) != BIND_TARGET | BIND_SHADER || support(format) & AUTOGEN == 0) {
        return Err(BAD);
    }
    let (levels, _) = layout(unit, size, count, array).ok_or(Refused::Answer(E_OUTOFMEMORY))?;
    Ok(Resource { shape, desc: Vec::new(), format, unit, mips: count, array, samples, usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels, memory: Memory::Host(Contents::default()) })
}

/// D3D11_TEXTURE1D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 幅は 16384、枚は 2048 まで。立方体にはならない @test(sake::guests d3d11lines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Resource, Refused>)]
fn linear(desc: [u32; 8]) -> Result<Resource, Refused> {
    let [width, asked, array, format, usage, bind, cpu, misc] = desc;
    if width >= LONGEST || array > MOST_SLICES || misc & MISC_CUBE != 0 {
        return Err(BAD);
    }
    let texels = Texels { size: [width, 1, 1], mips: asked, array, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Line, texels, TEXTURE_1D)?;
    Ok(Resource { desc: vec![width, made.mips, array, format, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 立方体は正方形で枚が 6 の倍数、標本の数は形が受けて質が 0 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Resource, Refused>)]
fn plane(desc: [u32; 11]) -> Result<Resource, Refused> {
    let [width, height, asked, array, format, samples, grade, usage, bind, cpu, misc] = desc;
    if width > LONGEST || height > LONGEST {
        return Err(Refused::Unmeasured(D3d11Case::HugeTexture));
    }
    let cube = misc & MISC_CUBE != 0 && (width != height || !array.is_multiple_of(6));
    let sampled = samples.is_power_of_two() && samples <= 16 && quality(table(format), samples).is_ok_and(|levels| grade < levels);
    if cube || !sampled || array > MOST_SLICES {
        return Err(BAD);
    }
    let texels = Texels { size: [width, height, 1], mips: asked, array, format, samples, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Plane, texels, TEXTURE_2D)?;
    Ok(Resource { desc: vec![width, height, made.mips, array, format, samples, grade, usage, bind, cpu, misc], ..made })
}

/// 画面へ出す鎖の裏の面 (2D のテクスチャ) の、中身が 0 の資源。
///
/// # 契約
/// - 拒む: 測っていない寸法か形は `Unmeasured`、大きさが尽きれば E_OUTOFMEMORY
/// - 後: 1 段・1 枚・標本 1 つの、描く先とシェーダの資源になる DEFAULT のテクスチャ @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と番号はどの値でも ([`plane`] が確かめる)
#[flux_rs::spec(fn([u32; _], u32) -> Result<Resource, Refused>)]
pub(in crate::win) fn back_buffer([width, height]: [u32; 2], format: u32) -> Result<Resource, Refused> {
    let resource = plane([width, height, 1, 1, format, 1, 0, 0, BIND_SHADER | BIND_TARGET, 0, 0])?;
    let len = total(&resource).filter(|len| *len <= i32::MAX.unsigned_abs()).and_then(|len| usize::try_from(len).ok());
    let len = len.ok_or(Refused::Answer(E_OUTOFMEMORY))?;
    Ok(Resource { memory: Memory::Host(Contents::of(vec![0; len])), ..resource })
}

/// D3D11_TEXTURE3D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 深さの面にはならず、一辺は 2048 まで @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
#[flux_rs::spec(fn([u32; _]) -> Result<Resource, Refused>)]
fn volume(desc: [u32; 9]) -> Result<Resource, Refused> {
    let [width, height, depth, asked, format, usage, bind, cpu, misc] = desc;
    if [width, height, depth].iter().any(|edge| *edge > DEEPEST) || bind & BIND_DEPTH != 0 || misc & MISC_CUBE != 0 {
        return Err(BAD);
    }
    let texels = Texels { size: [width, height, depth], mips: asked, array: 1, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Volume, texels, TEXTURE_3D)?;
    Ok(Resource { desc: vec![width, height, depth, made.mips, format, usage, bind, cpu, misc], ..made })
}

/// 資源の中身のバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 全ての段と枚を並べたバイト数
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Resource) -> Option<u32>)]
pub(super) fn total(resource: &Resource) -> Option<u32> {
    if resource.shape == Shape::Buffer {
        return resource.levels.first().map(|level| level.slice);
    }
    let first = resource.levels.first()?.size;
    layout(resource.unit, first, resource.mips, resource.array).map(|(_, len)| len)
}

/// `resource` の中身を 0 で確保し、装置 `device` の子として作る。
///
/// # 契約
/// - 拒む: 確保の途中で止まれば `End`
/// - 後: 見せる参照 1 の資源の主な面。確保できなければ `Ok(None)` @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保した後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Resource) -> Result<Option<u32>, End>)]
fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, device: Id, mut resource: Resource) -> Result<Option<u32>, End> {
    let Some(len) = total(&resource).filter(|len| *len <= i32::MAX.unsigned_abs()) else {
        return Ok(None);
    };
    resource.memory = if matches!(resource.usage, Usage::Dynamic | Usage::Staging) {
        let Some(base) = needs::allocate_surface(ctx, len)? else {
            return Ok(None);
        };
        Memory::Guest(base)
    } else {
        let len = usize::try_from(len).map_err(|_| crate::win::state("資源の中身の長さ"))?;
        Memory::Host(Contents::of(vec![0; len]))
    };
    make(ctx, Kind::Child(Child::Resource(Box::new(resource))), vec![device], Vec::new()).map(Some)
}

/// 初めの中身 (D3D11_SUBRESOURCE_DATA の並び) を読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 番ごとの、詰めた行の並び。番のどれかのデータが NULL なら `Ok(None)` @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, &Resource, u32) -> Result<Option<Vec<Vec<u8>>>, End>)]
fn initial(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, resource: &Resource, data: u32) -> Result<Option<Vec<Vec<u8>>>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let mut parts = Vec::new();
    for sub in 0..resource.subs() {
        let entry = sub.checked_mul(12).and_then(|at| data.checked_add(at)).ok_or_else(bad)?;
        let [memory, row, slice]: [u32; 3] = abi::read_value(ctx.process(), ctx.env(), Va::new(entry)).or_unsupported(api, D3d11Case::BadPointer)?;
        if memory == 0 {
            return Ok(None);
        }
        let part = resource.part(sub).ok_or_else(bad)?;
        parts.push(super::copy::gather(ctx, api, resource.unit, part.level.size, (memory, row, slice))?);
    }
    Ok(Some(parts))
}

/// 確かめた資源を作り、初めの中身を写し、`out` へ書く。
///
/// # 契約
/// - 拒む: 測っていない組、読み書きできない番地なら `End`
/// - 後: 誤った説明は E_INVALIDARG (出力先があれば NULL を書く)。出力先が NULL なら作らず S_FALSE。確保できなければ E_OUTOFMEMORY。他は装置の参照を一つ持つ参照 1 の資源で S_OK @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Result<Resource, Refused>, (u32, u32)) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, checked: Result<Resource, Refused>, (data, out): (u32, u32)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this)?.0;
    let resource = match checked {
        Ok(resource) => resource,
        Err(refused) => return failed(ctx, api, out, refused),
    };
    let contents = if data == 0 { None } else { Some(initial(ctx, api, &resource, data)?) };
    if contents == Some(None) || (contents.is_none() && resource.usage == Usage::Immutable) || (contents.is_some() && resource.samples > 1) {
        return failed(ctx, api, out, BAD);
    }
    if out == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let Some(made) = settle(ctx, device, resource)? else {
        return failed(ctx, api, out, Refused::Answer(E_OUTOFMEMORY));
    };
    let id = ctx.dll().id(api, made)?;
    for (sub, rows) in contents.flatten().unwrap_or_default().into_iter().enumerate() {
        let part = u32::try_from(sub).ok().and_then(|sub| ctx.dll().resource_of(id).ok()?.part(sub));
        let part = part.ok_or(unsupported(api, D3d11Case::BadPointer))?;
        super::copy::scatter(ctx, id, part, ([0; 3], part.level.size), &rows)?;
    }
    put(ctx, api, out, &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 作れなかった答え。
///
/// # 契約
/// - 拒む: 測っていない組、書けない出力先なら `End`
/// - 後: 出力先があれば NULL を書き、拒む答えを返す @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Refused) -> Result<Reply, End>)]
pub(super) fn failed(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: u32, refused: Refused) -> Result<Reply, End> {
    let code = refused.code(api)?;
    if out != 0 {
        put(ctx, api, out, &0u32.to_le_bytes())?;
    }
    Ok(Reply::Return(code))
}

/// ゲストの説明の語を読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: NULL は `Ok(None)`、他は `N` 語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32) -> Result<Option<[u32; N]>, End>)]
pub(super) fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, desc: u32) -> Result<Option<[u32; N]>, End> {
    if desc == 0 {
        return Ok(None);
    }
    abi::read_value(ctx.process(), ctx.env(), Va::new(desc)).or_unsupported(api, D3d11Case::BadPointer).map(Some)
}

/// ID3D11Device::CreateBuffer。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のバッファで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateBuffer";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(buffer);
    finish(ctx, API, this, checked, (data, out))
}

/// ID3D11Device::CreateTexture1D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11lines::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_texture1d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture1D";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(linear);
    finish(ctx, API, this, checked, (data, out))
}

/// ID3D11Device::CreateTexture2D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形・寸法、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_texture2d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture2D";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(plane);
    finish(ctx, API, this, checked, (data, out))
}

/// ID3D11Device::CreateTexture3D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_texture3d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture3D";
    let checked = words(ctx, API, desc)?.ok_or(BAD).and_then(volume);
    finish(ctx, API, this, checked, (data, out))
}
