//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態と、説明を尋ねる方法。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, Number, SingleBits};
use super::Kind as Child;
use super::store::{Level, Memory};
use sake_d3d11_core::unit::Unit;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Id, Kind, put};
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 使い方 (D3D11_USAGE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Usage {
    /// D3D11_USAGE_DEFAULT。
    #[save(1)]
    Default,
    /// D3D11_USAGE_IMMUTABLE。
    #[save(2)]
    Immutable,
    /// D3D11_USAGE_DYNAMIC。
    #[save(3)]
    Dynamic,
    /// D3D11_USAGE_STAGING。
    #[save(4)]
    Staging,
}

/// D3D11_BIND_VERTEX_BUFFER。
pub(crate) const BIND_VERTEX: u32 = 1;
/// D3D11_BIND_INDEX_BUFFER。
pub(crate) const BIND_INDEX: u32 = 2;
/// D3D11_BIND_CONSTANT_BUFFER。
pub(crate) const BIND_CONSTANT: u32 = 4;
/// D3D11_BIND_SHADER_RESOURCE。
pub(crate) const BIND_SHADER: u32 = 8;
/// D3D11_BIND_STREAM_OUTPUT。
pub(crate) const BIND_STREAM: u32 = 0x10;
/// D3D11_BIND_RENDER_TARGET。
pub(crate) const BIND_TARGET: u32 = 0x20;
/// D3D11_BIND_DEPTH_STENCIL。
pub(crate) const BIND_DEPTH: u32 = 0x40;
/// D3D11_BIND_UNORDERED_ACCESS。
pub(crate) const BIND_UNORDERED: u32 = 0x80;

/// D3D11_CPU_ACCESS_WRITE。
pub(crate) const CPU_WRITE: u32 = 0x1_0000;
/// D3D11_CPU_ACCESS_READ。
pub(crate) const CPU_READ: u32 = 0x2_0000;

/// D3D11_RESOURCE_MISC_GENERATE_MIPS。
pub(crate) const MISC_MIPS: u32 = 1;
/// D3D11_RESOURCE_MISC_TEXTURECUBE。
pub(crate) const MISC_CUBE: u32 = 4;
/// D3D11_RESOURCE_MISC_RESOURCE_CLAMP。
pub(crate) const MISC_CLAMP: u32 = 0x80;
/// D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS。
pub(crate) const MISC_INDIRECT: u32 = 0x10;
/// D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS。
pub(crate) const MISC_RAW: u32 = 0x20;
/// D3D11_RESOURCE_MISC_BUFFER_STRUCTURED。
pub(crate) const MISC_STRUCTURED: u32 = 0x40;

/// 作ったときの追い出しの優先度 (DXGI_RESOURCE_PRIORITY_NORMAL)。
pub(crate) const NORMAL: u32 = 0x7800_0000;

/// 次元 (値は D3D11_RESOURCE_DIMENSION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Shape {
    /// ID3D11Buffer。
    #[save(1)]
    Buffer,
    /// ID3D11Texture1D。
    #[save(2)]
    Line,
    /// ID3D11Texture2D。
    #[save(3)]
    Plane,
    /// ID3D11Texture3D。
    #[save(4)]
    Volume,
}

/// 資源。
#[derive(Debug, Save)]
pub(crate) struct Resource {
    /// 次元。
    #[save(1)]
    pub(crate) shape: Shape,
    /// GetDesc の書く語。
    #[save(2)]
    pub(crate) desc: Vec<u32>,
    /// 形 (DXGI_FORMAT、バッファは 0)。
    #[save(3)]
    pub(crate) format: u32,
    /// 画素の単位 (バッファは 1 バイト)。
    #[save(4)]
    pub(crate) unit: Unit,
    /// 段の数 (`levels` の長さ)。
    #[save(5)]
    pub(crate) mips: u32,
    /// 枚の数。
    #[save(6)]
    pub(crate) array: u32,
    /// 画素ごとの標本の数。
    #[save(7)]
    pub(crate) samples: u32,
    /// 使い方。
    #[save(8)]
    pub(crate) usage: Usage,
    /// 結び先の旗。
    #[save(9)]
    pub(crate) bind: u32,
    /// CPU の触り方の旗。
    #[save(10)]
    pub(crate) cpu: u32,
    /// その他の旗。
    #[save(11)]
    pub(crate) misc: u32,
    /// 追い出しの優先度 (DXGI_RESOURCE_PRIORITY)。
    #[save(12)]
    pub(crate) priority: u32,
    /// 使う段の下限 (単精度のビットの並び)。
    #[save(13)]
    pub(crate) floor: u32,
    /// 段の並び。
    #[save(14)]
    pub(crate) levels: Vec<Level>,
    /// 中身。
    #[save(15)]
    pub(crate) memory: Memory,
}

/// 一つの番 (段と枚)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    /// 段。
    pub(crate) level: Level,
    /// 中身の中の先頭。
    pub(crate) offset: u32,
}

impl Resource {
    /// 番の数。
    ///
    /// # 契約
    /// - 後: 段の数と枚の数の積 (どちらも作るときに上限を確かめた) @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub(crate) const fn subs(&self) -> u32 {
        self.mips.saturating_mul(self.array)
    }

    /// 番 `sub` (D3D11CalcSubresource の番号) の段と先頭。
    ///
    /// # 契約
    /// - 拒む: 番の外なら `None`
    /// - 後: 段は `sub` を段の数で割った余り、枚は商 @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は拒む)
    pub(crate) fn part(&self, sub: u32) -> Option<Part> {
        let (slice, level) = (sub.checked_div(self.mips)?, sub.checked_rem(self.mips)?);
        self.at(level, slice)
    }

    /// 段 `level`・枚 `slice` の段と先頭。
    ///
    /// # 契約
    /// - 拒む: 外なら `None`
    /// - 後: その段と、枚の先頭 @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は拒む)
    pub(crate) fn at(&self, level: u32, slice: u32) -> Option<Part> {
        let level = *self.levels.get(usize::try_from(level).ok()?)?;
        if slice >= self.array {
            return None;
        }
        let offset = level.offset.checked_add(level.slice.checked_mul(slice)?)?;
        Some(Part { level, offset })
    }
}

/// 渡された `bits` (単精度) から作る、使う段の下限。
///
/// # 契約
/// - 拒む: 正の無限大か非数なら `None` (前の下限のまま)
/// - 後: 0 に近すぎて指数の無い数は同じ符号の 0、他は `bits` @test(sake::guests d3d11tags::the_default_host_matches_windows) @kani(d3d11_level_floor)
///
/// 篩型で絞らない: どのビットの並びでも (数でない物は捨てる)
pub(super) const fn level_floor(bits: u32) -> Option<u32> {
    let number = f32::from_bits(bits);
    if number.is_nan() || bits == f32::INFINITY.to_bits() {
        None
    } else if number.is_subnormal() {
        Some(bits & 0x8000_0000)
    } else {
        Some(bits)
    }
}

impl Dxgi {
    /// 番号 `id` の資源。
    pub(crate) fn resource_of(&self, id: Id) -> Result<&Resource, End> {
        let Kind::Child(Child::Resource(resource)) = &self.object(id)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// [`Dxgi::resource_of`] の書き換えられる形。
    pub(crate) fn resource_mut(&mut self, id: Id) -> Result<&mut Resource, End> {
        let Kind::Child(Child::Resource(resource)) = &mut self.object_mut(id)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// 面 `this` の資源の番号と状態。
    pub(crate) fn resource(&self, api: &'static str, this: u32) -> Result<(Id, &Resource), End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Resource(resource)) = &self.object(id)?.kind else {
            return Err(unsupported(api, D3d11Case::NotResource));
        };
        Ok((id, resource))
    }
}

/// ID3D11Resource::GetType。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: バッファは 1、1D は 2、2D は 3、3D は 4 を書く @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resource_type(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Resource::GetType";
    let kind = match ctx.dll().resource(API, this.0)?.1.shape {
        Shape::Buffer => 1u32,
        Shape::Line => 2,
        Shape::Plane => 3,
        Shape::Volume => 4,
    };
    put(ctx, API, out.get(), &kind.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 資源の GetDesc (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D)。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: 作ったときの説明を、段の数は数え直した値で書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resource_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Resource::GetDesc";
    let bytes: Vec<u8> = ctx.dll().resource(API, this.0)?.1.desc.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Resource::GetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 最後に決めた優先度、決めていなければ DXGI_RESOURCE_PRIORITY_NORMAL (0x78000000) @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_eviction_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().resource("ID3D11Resource::GetEvictionPriority", this.0)?.1.priority))
}

/// ID3D11Resource::SetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 優先度は、名前の無い値でもそのまま渡した値 @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_eviction_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, priority): (ComObject, Number)) -> Result<Reply, End> {
    let id = ctx.dll().resource("ID3D11Resource::SetEvictionPriority", this.0)?.0;
    ctx.dll_mut().resource_mut(id)?.priority = priority.0;
    Ok(Reply::Return(0))
}

/// 使い方 `usage` と結び先の旗 `bind` の資源の使い道 (DXGI_USAGE)。
///
/// # 契約
/// - 後: シェーダの入力・描く先・順番の無い見え方の旗の和に、DYNAMIC なら DXGI_CPU_ACCESS_DYNAMIC (1)、STAGING なら DXGI_CPU_ACCESS_SCRATCH (3) を足した値。他の結び先は現れない @test(sake::guests dxgiresource::the_default_host_matches_windows) @kani(d3d11_usage_flags)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Usage, u32) -> u32)]
pub(super) const fn purpose(usage: Usage, bind: u32) -> u32 {
    const INPUT: u32 = 0x10;
    const OUTPUT: u32 = 0x20;
    const UNORDERED: u32 = 0x400;
    let access = match usage {
        Usage::Default | Usage::Immutable => 0,
        Usage::Dynamic => 1,
        Usage::Staging => 3,
    };
    access
        | if bind & BIND_SHADER != 0 { INPUT } else { 0 }
        | if bind & BIND_TARGET != 0 { OUTPUT } else { 0 }
        | if bind & BIND_UNORDERED != 0 { UNORDERED } else { 0 }
}

/// IDXGIResource::GetUsage。
///
/// # 契約
/// - 拒む: 資源でないか、鎖の裏の面か、書けない出力先なら `End`
/// - 後: 使い道の旗を書いて S_OK @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_usage(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIResource::GetUsage";
    let dxgi = ctx.dll();
    let (id, resource) = dxgi.resource(API, this.0)?;
    if matches!(dxgi.object(dxgi.parent(id)?)?.kind, Kind::SwapChain(_)) {
        return Err(unsupported(API, DxgiCase::BufferUsage));
    }
    let usage = purpose(resource.usage, resource.bind);
    put(ctx, API, out.get(), &usage.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIResource::GetEvictionPriority。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: ID3D11Resource::GetEvictionPriority の答えを書いて S_OK @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn write_eviction_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIResource::GetEvictionPriority";
    let priority = ctx.dll().resource(API, this.0)?.1.priority;
    put(ctx, API, out.get(), &priority.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::SetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 下限を持てる旗 (D3D11_RESOURCE_MISC_RESOURCE_CLAMP) のある資源の下限は渡した値。旗が無いか、正の無限大か非数なら前のまま @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, floor): (ComObject, ComObject, SingleBits)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetResourceMinLOD";
    ctx.dll().context(API, this.0)?;
    let id = ctx.dll().resource(API, resource.0)?.0;
    let resource = ctx.dll_mut().resource_mut(id)?;
    if resource.misc & MISC_CLAMP != 0
        && let Some(floor) = level_floor(floor.0)
    {
        resource.floor = floor;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::GetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 最後に受けた下限 (初めは 0) を単精度で返す @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn get_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetResourceMinLOD";
    ctx.dll().context(API, this.0)?;
    Ok(Reply::ReturnSingle(ctx.dll().resource(API, resource.0)?.1.floor))
}
