//! IDirect3DDevice の行列の方法と Initialize。行列の表の計算は [`sake_ddraw_core::matrices`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Index};
use sake::win::ctx::Ctx;
use sake::win::{api::unsupported, state};
use sake_ddraw_core::matrices::{Matrices, Refusal};

use super::super::api::{DD_OK, read_words, write_out, write_words};
use super::early::any_early_mut;
use crate::ddraw::Ddraw;
use crate::ddraw::cases::DdrawCase;

const E_INVALIDARG: u32 = 0x8007_0057;
const DDERR_ALREADYINITIALIZED: u32 = 0x8876_0005;

/// 装置の行列の表。
fn matrices<'a>(ctx: &'a mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<&'a mut Matrices, End> {
    Ok(&mut any_early_mut(ctx.dll_mut(), api, this)?.matrices)
}

/// 断る理由の答え。知らない番号は実行を止める。
fn answered(api: &'static str, refusal: Refusal) -> Result<Reply, End> {
    match refusal {
        Refusal::Zero => Ok(Reply::Return(E_INVALIDARG)),
        Refusal::Unknown => Err(unsupported(api, DdrawCase::UnknownMatrix)),
    }
}

/// IDirect3DDevice::Initialize。作った装置は初期化済み。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) const fn initialize_device_first(_ctx: &mut Ctx<'_, '_, Ddraw>, (_this, _direct3d, _guid, _desc): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(DDERR_ALREADYINITIALIZED))
}

/// IDirect3DDevice::CreateMatrix。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_matrix(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::CreateMatrix";
    let handle = matrices(ctx, API, this.0)?.create().ok_or(state("行列の番号"))?;
    write_out(ctx, API, out.get(), &handle.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice::SetMatrix。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_matrix(ctx: &mut Ctx<'_, '_, Ddraw>, (this, handle, data): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::SetMatrix";
    let words = read_words(ctx, API, data.get())?;
    match matrices(ctx, API, this.0)?.set(handle.0, words) {
        Ok(()) => Ok(Reply::Return(DD_OK)),
        Err(refusal) => answered(API, refusal),
    }
}

/// IDirect3DDevice::GetMatrix。断るときは出力を書かない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_matrix(ctx: &mut Ctx<'_, '_, Ddraw>, (this, handle, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::GetMatrix";
    match matrices(ctx, API, this.0)?.get(handle.0) {
        Ok(words) => {
            write_words(ctx, API, out.get(), &words)?;
            Ok(Reply::Return(DD_OK))
        }
        Err(refusal) => answered(API, refusal),
    }
}

/// IDirect3DDevice::DeleteMatrix。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn delete_matrix(ctx: &mut Ctx<'_, '_, Ddraw>, (this, handle): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::DeleteMatrix";
    match matrices(ctx, API, this.0)?.delete(handle.0) {
        Ok(()) => Ok(Reply::Return(DD_OK)),
        Err(refusal) => answered(API, refusal),
    }
}
