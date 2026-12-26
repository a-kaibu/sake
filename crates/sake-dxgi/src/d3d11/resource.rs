//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態と、説明を尋ねる方法。

use sake::guest::Va;
use sake::win::args::{ComObject, Number, SingleBits};
use super::Kind as Child;
use super::store::Memory;
use sake_d3d11_core::resource::{self, MISC_CLAMP, Shape, level_floor, purpose};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Kind, put};
use sake_d3d11_core::lives::Id;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 中身のある所を持つ資源。
pub(crate) type Resource = resource::Resource<Memory>;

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

/// 版1のテクスチャの GetDesc1。
///
/// # 契約
/// - 拒む: 資源でないか、書けない出力先なら `End`
/// - 後: GetDesc の語の後に並べ方を書く @test(sake::guests d3d11planes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn resource_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Resource::GetDesc1";
    let resource = ctx.dll().resource(API, this.0)?.1;
    let bytes: Vec<u8> = resource.desc.iter().chain(core::iter::once(&resource.layout)).flat_map(|word| word.to_le_bytes()).collect();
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
