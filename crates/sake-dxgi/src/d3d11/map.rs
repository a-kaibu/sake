//! 資源をゲストのメモリに写す方法 (Map・Unmap)。中身は初めからゲストのメモリにあるので、番地と歩幅を答える。

use sake_d3d11_core::address::Table;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake_d3d11_core::map::{Access, MapTarget, allowed, openable};
use sake_d3d11_core::resource::Usage;
use super::resource::Resource;
use super::command::{map_deferred, unmap_deferred};
use super::store::Memory;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{put, put_words};
use crate::dxgi::{Dxgi, E_INVALIDARG};
use sake::win::ole32::com::S_OK;

/// ID3D11DeviceContext::Map。
///
/// # 契約
/// - 拒む: 文脈と資源でない、DO_NOT_WAIT を付けた STAGING の写し、書けない出力先なら `End`
/// - 後: 出力先が NULL なら、[`openable`] な DEFAULT のテクスチャの番を開いて S_OK、他は E_INVALIDARG。写せれば D3D11_MAPPED_SUBRESOURCE に 16 の倍数の番地・行の歩幅・面の歩幅を書いて S_OK。写せない写し方・旗・番は番地にだけ 0 を書いて E_INVALIDARG @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, kind, flags, out): (ComObject, ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Map";
    let context = ctx.dll().context(API, this.0)?;
    if ctx.dll().deferred(context)? {
        return map_deferred(ctx, API, context, (resource, sub, kind, flags, out));
    }
    let (id, found) = ctx.dll().resource(API, resource.0)?;
    if out.get() == 0 {
        let access = Access::of(kind.0).filter(|access| openable(found.shape, found.usage, found.cpu, *access));
        if found.part(sub.0).is_none() || flags.0 != 0 || access.is_none() {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        ctx.dll_mut().resource_mut(id)?.opened.insert(sub.0, kind.0);
        return Ok(Reply::Return(S_OK));
    }
    let mapped = located(API, found, (sub.0, kind.0, flags.0))?;
    let Some(words) = mapped else {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_INVALIDARG));
    };
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::Unmap — 直ちの文脈では、写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 番地を渡さずに開いた番を閉じ、他は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11subres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unmap(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub): (ComObject, ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Unmap";
    let context = ctx.dll().context(API, this.0)?;
    if ctx.dll().deferred(context)? {
        return unmap_deferred(ctx, API, context, resource, sub);
    }
    let (id, _) = ctx.dll().resource(API, resource.0)?;
    ctx.dll_mut().resource_mut(id)?.opened.remove(&sub.0);
    Ok(Reply::Return(0))
}

/// 資源の番 `sub` を写し方 `kind`・旗 `flags` で写した番地・行の歩幅・面の歩幅。
///
/// # 契約
/// - 拒む: DO_NOT_WAIT などの旗を付けた STAGING の写しは `End`
/// - 後: 写せない写し方・旗・番は `None` @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d10res::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (全ての値を確かめる)
pub(super) fn located(api: &'static str, found: &Resource, (sub, kind, flags): (u32, u32, u32)) -> Result<Option<[u32; 3]>, End> {
    if flags != 0 && found.usage == Usage::Staging {
        return Err(unsupported(api, D3d11Case::MapFlags));
    }
    let part = found.part(sub).filter(|_| flags == 0 && allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind));
    Ok(match (&found.memory, part) {
        (Memory::Guest(base), Some(part)) => Table { base: base.get(), stride: 1 }.at(part.offset).map(|data| [data, part.level.row, part.level.slice]),
        _ => None,
    })
}
