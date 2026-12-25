//! 資源の中身の読み書き。段と枚の置き方は [`sake_d3d11_core::layout`]。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::needs;
use sake_d3d11_core::lives::Id;
use sake_raster::shading::contents::Contents;

/// 資源の中身のある所。
#[derive(Debug, Save)]
pub(crate) enum Memory {
    /// ゲストから見えない資源。
    #[save(1)]
    Host(#[save(1)] Contents),
    /// 写像できる資源 (ゲストのメモリの領域)。
    #[save(2)]
    Guest(#[save(1)] Va),
}

/// 資源 `id` の中身の `offset` から `len` バイト。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn read(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    // 塗った中身は資源が持ち続けるので、続けて読んでも塗るのは一度。
    let base = match &mut ctx.dll_mut().resource_mut(id)?.memory {
        Memory::Host(contents) => {
            contents.settle();
            return cut(&contents.bytes(), offset, len).map(<[u8]>::to_vec).ok_or(outside());
        }
        Memory::Guest(base) => *base,
    };
    needs::read_surface(ctx, base, offset, len)
}

/// 資源 `id` の中身の `offset` から `bytes` を書く。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, &[u8]) -> Result<(), End>)]
pub(crate) fn write(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, bytes: &[u8]) -> Result<(), End> {
    let base = match &mut ctx.dll_mut().resource_mut(id)?.memory {
        Memory::Host(contents) => {
            return contents.change(|all| {
                let place = usize::try_from(offset).ok().and_then(|start| all.get_mut(start..start.checked_add(bytes.len())?));
                place.ok_or(outside())?.copy_from_slice(bytes);
                Ok(())
            });
        }
        Memory::Guest(base) => *base,
    };
    needs::write_surface(ctx, base, offset, bytes)
}

/// 資源 `id` の全体の、今の中身。
///
/// # 契約
/// - 拒む: 資源でなければ内部の不変条件の違反
/// - 後: 後で資源が変わっても変わらない中身
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id) -> Result<Contents, End>)]
pub(crate) fn contents(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<Contents, End> {
    let resource = ctx.dll().resource_of(id)?;
    let (base, len) = match &resource.memory {
        Memory::Host(contents) => return Ok(contents.clone()),
        Memory::Guest(base) => (*base, resource.total().ok_or(outside())?),
    };
    needs::read_surface(ctx, base, 0, len).map(Contents::of)
}

/// 資源 `id` の中身を `new` にする。
///
/// # 契約
/// - 拒む: 中身をホストが持つ資源でなければ内部の不変条件の違反
/// - 後: 中身は `new`
/// - 変える: dxgi
/// - 失敗: 何も変えない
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

/// `bytes` の `offset` から `len` バイト。
fn cut(bytes: &[u8], offset: u32, len: u32) -> Option<&[u8]> {
    let start = usize::try_from(offset).ok()?;
    bytes.get(start..start.checked_add(usize::try_from(len).ok()?)?)
}
