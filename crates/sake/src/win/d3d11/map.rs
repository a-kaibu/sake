//! 資源をゲストのメモリに写す方法 (Map・Unmap)。中身は初めからゲストのメモリにあるので、番地と歩幅を答える。

use crate::guest::Va;
use crate::win::args::{ComObject, Flags, Index, ValueType};
use super::resource::{CPU_READ, CPU_WRITE, Usage};
use super::store::Memory;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::{put, put_words};
use crate::win::dxgi::{Dxgi, E_INVALIDARG};
use crate::win::ole32::com::S_OK;

/// 使い方 `usage`・CPU の触り方 `cpu` の資源を、写し方 `kind` (D3D11_MAP) で写せるか。
///
/// # 契約
/// - 後: DYNAMIC は WRITE_DISCARD と WRITE_NO_OVERWRITE、STAGING は READ・WRITE・READ_WRITE のうち CPU の触り方が許すもの、他はどれも写せない @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_map_kinds)
///
/// 篩型で絞らない: 写し方はどの値でも (全ての語で定まる)
pub(super) const fn allowed(usage: Usage, cpu: u32, kind: u32) -> bool {
    match (usage, kind) {
        (Usage::Dynamic, 4 | 5) => true,
        (Usage::Staging, 1) => cpu & CPU_READ != 0,
        (Usage::Staging, 2) => cpu & CPU_WRITE != 0,
        (Usage::Staging, 3) => cpu & (CPU_READ | CPU_WRITE) == CPU_READ | CPU_WRITE,
        _ => false,
    }
}

/// ID3D11DeviceContext::Map。
///
/// # 契約
/// - 拒む: 文脈と資源でない、DO_NOT_WAIT を付けた STAGING の写し、書けない出力先なら `End`
/// - 後: 写せれば D3D11_MAPPED_SUBRESOURCE に 16 の倍数の番地・行の歩幅・面の歩幅を書いて S_OK。写せない写し方・旗・番は番地にだけ 0 を書いて E_INVALIDARG @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, kind, flags, out): (ComObject, ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Map";
    ctx.dll().context(API, this.0)?;
    let (_, found) = ctx.dll().resource(API, resource.0)?;
    if flags.0 != 0 && found.usage == Usage::Staging {
        return Err(unsupported(API, D3d11Case::MapFlags));
    }
    let part = found.part(sub.0).filter(|_| flags.0 == 0 && allowed(found.usage, found.cpu, kind.0));
    let mapped = match (&found.memory, part) {
        (Memory::Guest(base), Some(part)) => base.get().checked_add(part.offset).map(|data| [data, part.level.row, part.level.slice]),
        _ => None,
    };
    let Some(words) = mapped else {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_INVALIDARG));
    };
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::Unmap — 写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unmap(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, _sub): (ComObject, ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Unmap";
    ctx.dll().context(API, this.0)?;
    ctx.dll().resource(API, resource.0)?;
    Ok(Reply::Return(0))
}
