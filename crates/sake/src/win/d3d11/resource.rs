//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態と、説明を尋ねる方法。

use super::Kind as Child;
use super::store::{Level, Memory};
use super::unit::Unit;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::{Id, Kind, put};
use crate::win::ole32::com::S_OK;
use crate::win::state;

/// 使い方 (D3D11_USAGE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Usage {
    /// D3D11_USAGE_DEFAULT。
    Default,
    /// D3D11_USAGE_IMMUTABLE。
    Immutable,
    /// D3D11_USAGE_DYNAMIC。
    Dynamic,
    /// D3D11_USAGE_STAGING。
    Staging,
}

/// D3D11_BIND_VERTEX_BUFFER。
pub(in crate::win) const BIND_VERTEX: u32 = 1;
/// D3D11_BIND_INDEX_BUFFER。
pub(in crate::win) const BIND_INDEX: u32 = 2;
/// D3D11_BIND_CONSTANT_BUFFER。
pub(in crate::win) const BIND_CONSTANT: u32 = 4;
/// D3D11_BIND_SHADER_RESOURCE。
pub(in crate::win) const BIND_SHADER: u32 = 8;
/// D3D11_BIND_STREAM_OUTPUT。
pub(in crate::win) const BIND_STREAM: u32 = 0x10;
/// D3D11_BIND_RENDER_TARGET。
pub(in crate::win) const BIND_TARGET: u32 = 0x20;
/// D3D11_BIND_DEPTH_STENCIL。
pub(in crate::win) const BIND_DEPTH: u32 = 0x40;
/// D3D11_BIND_UNORDERED_ACCESS。
pub(in crate::win) const BIND_UNORDERED: u32 = 0x80;

/// D3D11_CPU_ACCESS_WRITE。
pub(in crate::win) const CPU_WRITE: u32 = 0x1_0000;
/// D3D11_CPU_ACCESS_READ。
pub(in crate::win) const CPU_READ: u32 = 0x2_0000;

/// D3D11_RESOURCE_MISC_GENERATE_MIPS。
pub(in crate::win) const MISC_MIPS: u32 = 1;
/// D3D11_RESOURCE_MISC_TEXTURECUBE。
pub(in crate::win) const MISC_CUBE: u32 = 4;
/// D3D11_RESOURCE_MISC_RESOURCE_CLAMP。
pub(in crate::win) const MISC_CLAMP: u32 = 0x80;
/// D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS。
pub(in crate::win) const MISC_INDIRECT: u32 = 0x10;
/// D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS。
pub(in crate::win) const MISC_RAW: u32 = 0x20;
/// D3D11_RESOURCE_MISC_BUFFER_STRUCTURED。
pub(in crate::win) const MISC_STRUCTURED: u32 = 0x40;

/// 作ったときの追い出しの優先度 (DXGI_RESOURCE_PRIORITY_NORMAL)。
pub(in crate::win) const NORMAL: u32 = 0x7800_0000;

/// 次元 (値は D3D11_RESOURCE_DIMENSION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Shape {
    /// ID3D11Buffer。
    Buffer,
    /// ID3D11Texture1D。
    Line,
    /// ID3D11Texture2D。
    Plane,
    /// ID3D11Texture3D。
    Volume,
}

/// 資源。
#[derive(Debug)]
pub(in crate::win) struct Resource {
    /// 次元。
    pub(in crate::win) shape: Shape,
    /// GetDesc の書く語。
    pub(in crate::win) desc: Vec<u32>,
    /// 形 (DXGI_FORMAT、バッファは 0)。
    pub(in crate::win) format: u32,
    /// 画素の単位 (バッファは 1 バイト)。
    pub(in crate::win) unit: Unit,
    /// 段の数 (`levels` の長さ)。
    pub(in crate::win) mips: u32,
    /// 枚の数。
    pub(in crate::win) array: u32,
    /// 画素ごとの標本の数。
    pub(in crate::win) samples: u32,
    /// 使い方。
    pub(in crate::win) usage: Usage,
    /// 結び先の旗。
    pub(in crate::win) bind: u32,
    /// CPU の触り方の旗。
    pub(in crate::win) cpu: u32,
    /// その他の旗。
    pub(in crate::win) misc: u32,
    /// 追い出しの優先度 (DXGI_RESOURCE_PRIORITY)。
    pub(in crate::win) priority: u32,
    /// 使う段の下限 (単精度のビットの並び)。
    pub(in crate::win) floor: u32,
    /// 段の並び。
    pub(in crate::win) levels: Vec<Level>,
    /// 中身。
    pub(in crate::win) memory: Memory,
}

/// 一つの番 (段と枚)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Part {
    /// 段。
    pub(in crate::win) level: Level,
    /// 中身の中の先頭。
    pub(in crate::win) offset: u32,
}

impl Resource {
    /// 番の数。
    ///
    /// # 契約
    /// - 後: 段の数と枚の数の積 (どちらも作るときに上限を確かめた) @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(in crate::win) const fn subs(&self) -> u32 {
        self.mips.saturating_mul(self.array)
    }

    /// 番 `sub` (D3D11CalcSubresource の番号) の段と先頭。
    ///
    /// # 契約
    /// - 拒む: 番の外なら `None`
    /// - 後: 段は `sub` を段の数で割った余り、枚は商 @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Part>)]
    pub(in crate::win) fn part(&self, sub: u32) -> Option<Part> {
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
    #[flux_rs::spec(fn(&Self, u32, u32) -> Option<Part>)]
    pub(in crate::win) fn at(&self, level: u32, slice: u32) -> Option<Part> {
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
#[flux_rs::spec(fn(u32) -> Option<u32>)]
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
    ///
    /// # 契約
    /// - 拒む: 資源でなければ内部の不変条件の違反
    /// - 後: 資源の状態
    /// - 失敗: 何も変えない
    pub(in crate::win) fn resource_of(&self, id: Id) -> Result<&Resource, End> {
        let Kind::Child(Child::Resource(resource)) = &self.object(id)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// [`Dxgi::resource_of`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: 資源でなければ内部の不変条件の違反
    /// - 後: 資源の状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn resource_mut(&mut self, id: Id) -> Result<&mut Resource, End> {
        let Kind::Child(Child::Resource(resource)) = &mut self.object_mut(id)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// 面 `this` の資源の番号と状態。
    ///
    /// # 契約
    /// - 拒む: 資源の面でなければ `End`
    /// - 後: 資源
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(Id, &Resource), End>)]
    pub(in crate::win) fn resource(&self, api: &'static str, this: u32) -> Result<(Id, &Resource), End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn resource_type(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Resource::GetType";
    let kind = match ctx.dll().resource(API, this)?.1.shape {
        Shape::Buffer => 1u32,
        Shape::Line => 2,
        Shape::Plane => 3,
        Shape::Volume => 4,
    };
    put(ctx, API, out, &kind.to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn resource_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Resource::GetDesc";
    let bytes: Vec<u8> = ctx.dll().resource(API, this)?.1.desc.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(ctx, API, out, &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_eviction_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().resource("ID3D11Resource::GetEvictionPriority", this)?.1.priority))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_eviction_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, priority): (u32, u32)) -> Result<Reply, End> {
    let id = ctx.dll().resource("ID3D11Resource::SetEvictionPriority", this)?.0;
    ctx.dll_mut().resource_mut(id)?.priority = priority;
    Ok(Reply::Return(0))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, floor): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetResourceMinLOD";
    ctx.dll().context(API, this)?;
    let id = ctx.dll().resource(API, resource)?.0;
    let resource = ctx.dll_mut().resource_mut(id)?;
    if resource.misc & MISC_CLAMP != 0
        && let Some(floor) = level_floor(floor)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetResourceMinLOD";
    ctx.dll().context(API, this)?;
    Ok(Reply::ReturnSingle(ctx.dll().resource(API, resource)?.1.floor))
}
