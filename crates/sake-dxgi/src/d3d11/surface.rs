//! 資源の IDXGISurface2 の面: 説明 (GetDesc)・写し (Map・Unmap)・元の資源 (GetResource)。
//!
//! 実機 (guest/dxgisurface.golden): 面の写し方は D3D11_MAP でなく DXGI_MAP の旗で、使い方と合わない旗は DXGI が断り
//! (最後のエラーは ERROR_MOD_NOT_FOUND)、CPU の触り方と合わない旗は Direct3D 11 が断る (最後のエラーは変わらない)。

use super::map::allowed;
use super::resource::Resource;
use sake_d3d11_core::resource::{Shape, Usage};
use super::store::Memory;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use crate::d3d11::Kind as Child;
use crate::dxgi::object::{Kind, hand_out, put, put_words};
use crate::dxgi::{Dxgi, E_INVALIDARG};
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 旗 DXGI_MAP_READ。
const READ: u32 = 1;
/// 旗 DXGI_MAP_WRITE。
const WRITE: u32 = 2;
/// 旗 DXGI_MAP_DISCARD。
const DISCARD: u32 = 4;

/// 使い方 `usage` の面の旗 `flags` (DXGI_MAP) に当たる、D3D11_MAP の写し方。
///
/// # 契約
/// - 拒む: DXGI が断る組なら `None` (0、写せない使い方、STAGING の DISCARD、DYNAMIC の READ と WRITE の無い DISCARD)
/// - 後: DISCARD なら WRITE_DISCARD (4)、他は READ と WRITE の旗の和 (どちらも無ければ、どの写し方でもない 0) @test(sake::guests dxgisurface::the_default_host_matches_windows) @kani(d3d11_surface_maps)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Usage, u32) -> Option<u32>)]
pub(super) const fn mapping(usage: Usage, flags: u32) -> Option<u32> {
    let (read, write, discard) = (flags & READ != 0, flags & WRITE != 0, flags & DISCARD != 0);
    let refused = match usage {
        Usage::Default | Usage::Immutable => true,
        Usage::Staging => discard,
        Usage::Dynamic => read || discard && !write,
    };
    if refused || flags == 0 {
        None
    } else if discard {
        Some(4)
    } else {
        Some(flags & (READ | WRITE))
    }
}

/// 資源の面の説明 (DXGI_SURFACE_DESC): 幅・高さ・形・標本の数と質。
///
/// # 契約
/// - 拒む: 面の無い 3D のテクスチャは `None`
/// - 後: 1D のテクスチャは高さ 1、バッファは幅がバイト数で高さ 1、2D でなければ標本は一つ @test(sake::guests dxgisurface::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Resource) -> Option<[u32; _]>)]
const fn described(resource: &Resource) -> Option<[u32; 5]> {
    match (resource.shape, resource.desc.as_slice()) {
        (Shape::Plane, [width, height, _, _, format, samples, grade, ..]) => Some([*width, *height, *format, *samples, *grade]),
        (Shape::Buffer | Shape::Line, [width, ..]) => Some([*width, 1, resource.format, 1, 0]),
        _ => None,
    }
}

/// IDXGISurface::GetDesc — シェーダの見え方の面は、見る資源の説明。
///
/// # 契約
/// - 拒む: 資源でもその見え方でもない、番の多い資源か違う形の見え方、書けない出力先なら `End`
/// - 後: 幅・高さ・形・標本の数と質を書いて S_OK @test(sake::guests dxgisurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn describe_surface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISurface::GetDesc";
    let dxgi = ctx.dll();
    let resource = if let Kind::Child(Child::View(view)) = &dxgi.object(dxgi.id(API, this.0)?)?.kind {
        let seen = dxgi.resource_of(view.resource)?;
        if seen.subs() != 1 || seen.format != view.format {
            return Err(unsupported(API, DxgiCase::ViewSurface));
        }
        seen
    } else {
        dxgi.resource(API, this.0)?.1
    };
    let words = described(resource).ok_or(state("面を持つ資源の形"))?;
    put_words(ctx, API, out, words)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGISurface::Map。
///
/// # 契約
/// - 拒む: 資源でない、写せる使い方のバッファの面、書けない出力先なら `End`
/// - 後: 写せれば行の歩幅と番地を書いて S_OK。DXGI が断る旗は最後のエラーを ERROR_MOD_NOT_FOUND にし、Direct3D 11 が断る写し方は変えず、どちらも何も書かずに E_INVALIDARG @test(sake::guests dxgisurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(crate) fn map_surface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDXGISurface::Map";
    let (_, found) = ctx.dll().resource(API, this.0)?;
    let Some(kind) = mapping(found.usage, flags.0) else {
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
        return Ok(Reply::Return(E_INVALIDARG));
    };
    if found.shape == Shape::Buffer {
        return Err(unsupported(API, DxgiCase::BufferSurface));
    }
    if !allowed(found.usage, found.cpu, kind) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let (Memory::Guest(base), Some(part)) = (&found.memory, found.part(0)) else {
        return Err(state("写せる資源の中身"));
    };
    put_words(ctx, API, out, [part.level.row, base.get()])?;
    Ok(Reply::Return(S_OK))
}

/// IDXGISurface::Unmap — 写していない面でも何も起こさない。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えずに S_OK @test(sake::guests dxgisurface::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn unmap_surface(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().resource("IDXGISurface::Unmap", this.0)?;
    Ok(Reply::Return(S_OK))
}

/// IDXGISurface2::GetResource — 面の資源の、`iid` に答える面と、面の番を書く。
///
/// # 契約
/// - 拒む: 資源でない、測っていない IID、書けない出力先なら `End`
/// - 後: 答えれば番 0 を書いて S_OK。答えない IID は番を書かず、NULL を書いて E_NOINTERFACE @test(sake::guests dxgisurface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out, index): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISurface2::GetResource";
    let id = ctx.dll().resource(API, this.0)?.0;
    let reply = hand_out(ctx, API, id, (iid, out))?;
    if matches!(reply, Reply::Return(S_OK)) {
        put(ctx, API, index.get(), &0u32.to_le_bytes())?;
    }
    Ok(reply)
}
