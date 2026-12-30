//! 資源の中身の読み書き。段と枚の置き方は [`sake_d3d11_core::layout`]。

pub(crate) use sake_d3d11_core::object::parts::Memory;
use sake_d3d11_core::object::contents;
use sake_d3d11_core::draw::Span;
use sake_winapi::guest::Guest;
use crate::dxgi::object::ended;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;
use sake_raster::shading::contents::Contents;

/// 止まる理由に書く方法の名。
const API: &str = "ID3D11DeviceContext";

/// 資源 `id` の中身の `offset` から `len` バイト。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn read(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    contents::read(&mut dll.objects, &mut Guest::new(env, process), id, Span { offset, len }).map_err(|halt| ended(API, halt))
}

/// 資源 `id` の中身の `offset` から `bytes` を書く。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, &[u8]) -> Result<(), End>)]
pub(crate) fn write(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, bytes: &[u8]) -> Result<(), End> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    contents::write(&mut dll.objects, &mut Guest::new(env, process), id, offset, bytes).map_err(|halt| ended(API, halt))
}

/// 資源 `id` の全体の、今の中身 ([`contents::whole`])。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id) -> Result<Contents, End>)]
pub(crate) fn contents(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<Contents, End> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    contents::whole(&dll.objects, &mut Guest::new(env, process), id).map_err(|halt| ended(API, halt))
}

/// 資源 `id` の中身を `new` にする。
///
/// # 契約
/// - 拒む: 中身をホストが持つ資源でなければ内部の不変条件の違反
/// - 後: 中身は `new`
#[flux_rs::spec(fn(&mut Dxgi, Id, Contents) -> Result<(), End>)]
pub(super) fn replace(dxgi: &mut Dxgi, id: Id, new: Contents) -> Result<(), End> {
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(outside()) };
    *old = new;
    Ok(())
}

/// 中身の外を触った。
const fn outside() -> End {
    sake::win::state("資源の中身の外を触った")
}
