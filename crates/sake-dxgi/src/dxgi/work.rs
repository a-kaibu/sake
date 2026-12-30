//! IDXGIDevice の残りの方法: 面を直に作る CreateSurface と、資源の居場所・手放し・取り戻し、仕事の終わりの知らせ。
//!
//! 実機 (guest/dxgiwork.golden・dxginotify.golden、CI の Windows): 資源はいつも共有のメモリに居る (DXGI_RESIDENCY は 2)。
//! 手放した資源の中身は取り戻すときに捨てられていない。手放し・取り戻しは、全ての資源が受けられるときだけ行う。

use sake_d3d11_core::address::Table;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Param};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::ole32::com::S_OK;
use sake::win::state;

use super::cases::DxgiCase;
use super::needs::{self, Named};
use super::object::{face, put};
use sake_d3d11_core::faces::Face;
use super::{Dxgi, E_INVALIDARG, INVALID_CALL};
use crate::d3d11::create::{code, settle};
use sake_d3d11_core::describe::{plane, surface_bind};

/// IDXGIDevice::CreateSurface。
///
/// # 契約
/// - 拒む: 装置でない、中身のある共有の指定、測っていない使い道や形、読み書きできない番地なら `End`
/// - 後: 共有の指定が空なら最後のエラーを ERROR_MOD_NOT_FOUND にして DXGI_ERROR_INVALID_CALL。誤った説明や使い道は E_INVALIDARG。他は `count` 個の新しいテクスチャの IDXGISurface を並べて S_OK。作らなければ出力先に触らない @test(sake::guests dxgiwork::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Param, Param, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_surface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, count, usage, shared, out): (ComObject, Va, Param, Param, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::CreateSurface";
    let device = ctx.dll().device(API, this.0)?.0;
    if shared.get() != 0 {
        let handle: u32 = abi::read_value(ctx.process(), ctx.env(), shared).or_unsupported(API, DxgiCase::BadPointer)?;
        if handle != 0 {
            return Err(unsupported(API, DxgiCase::SharedSurface));
        }
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
        return Ok(Reply::Return(INVALID_CALL));
    }
    let [width, height, format, samples, quality]: [u32; 5] = abi::read_value(ctx.process(), ctx.env(), desc).or_unsupported(API, DxgiCase::BadPointer)?;
    let bind = match surface_bind(usage.0).ok_or(unsupported(API, DxgiCase::SurfaceUsage))? {
        Ok(bind) => bind,
        Err(refused) => return Ok(Reply::Return(code(API, refused)?)),
    };
    let words = [width, height, 1, 1, format, samples, quality, 0, bind, 0, 0];
    if let Err(refused) = plane(words) {
        return Ok(Reply::Return(code(API, refused)?));
    }
    for slot in 0..count.0 {
        let resource = plane(words).map_err(|_| state("確かめた面の説明が拒まれた"))?;
        let main = settle(ctx, device, resource)?.ok_or(unsupported(API, DxgiCase::SurfaceMemory))?;
        let id = ctx.dll().id(API, main)?;
        let surface = face(ctx, id, Face::DxgiSurface)?;
        let at = Table { base: out.get(), stride: 4 }.at(slot).ok_or(unsupported(API, DxgiCase::BadPointer))?;
        put(ctx, API, at, &surface.to_le_bytes())?;
    }
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice2::EnqueueSetEvent。
///
/// sake の描画は呼んだ時に終わるので、イベントはすぐに立つ。
///
/// # 契約
/// - 拒む: 装置でない、イベントでない物のハンドルなら `End`
/// - 後: ハンドルが NULL か開いていなければ E_INVALIDARG。他はイベントを立てて S_OK @test(sake::guests dxgiwork::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Handle)) -> Result<Reply, End>)]
pub(super) fn enqueue_set_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this, event): (ComObject, Handle)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice2::EnqueueSetEvent";
    ctx.dll().device(API, this.0)?;
    let object = match needs::named(ctx, event) {
        Named::Event(object) => object,
        Named::Other => return Err(unsupported(API, DxgiCase::EventHandle)),
        Named::Nothing => return Ok(Reply::Return(E_INVALIDARG)),
    };
    needs::raise(ctx, object)?;
    Ok(Reply::Return(S_OK))
}
