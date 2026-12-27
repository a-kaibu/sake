//! ドラッグして落とす先の登録 (ole32 の `RegisterDragDrop`・`RevokeDragDrop`)。
//!
//! Windows 実機 (guest/dragdrop.golden) で測った。
//! - 登録はウィンドウのプロパティ `OleDropTargetInterface` に先の番地を、`OleEndPointID` に COM の側の番号を置き、AddRef を呼ぶ。
//!   取り消しは二つを外して Release を呼ぶ。成功した二つは最後のエラーを 0 にする。
//! - 先が NULL なら E_INVALIDARG。プロセスで OleInitialize を呼んだことが無ければ E_OUTOFMEMORY と ERROR_INVALID_PARAMETER。
//! - デスクトップのウィンドウはシェルが登録していて DRAGDROP_E_ALREADYREGISTERED。
//! - OLE を終えた後の登録は AddRef と Release を呼んで CO_E_NOTINITIALIZED。COM が終わって切り離した登録の取り消しは
//!   RPC_E_WRONG_THREAD と最後のエラー 0 で、プロパティは残る。
//!
//! 二つはウィンドウを持つ user32 の状態を使うので、ole32 の二つ目の葉の DLL としてここに定める。

use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::args::{ComObject, Hwnd};
use sake::win::callback::Then;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::object::{Method, call};
use sake::win::series::{self, Method as Call};

use crate::User;

sake::win::leaf::leaf!(Ole32);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 登録の関数。
static APIS: [Api; 2] = [
    row!(Ole32, "RegisterDragDrop", portable register_drag_drop),
    row!(Ole32, "RevokeDragDrop", portable revoke_drag_drop),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY (OLE を初期化していないスレッドの登録)。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// DRAGDROP_E_NOTREGISTERED。
const NOT_REGISTERED: u32 = 0x8004_0100;
/// DRAGDROP_E_ALREADYREGISTERED。
const ALREADY_REGISTERED: u32 = 0x8004_0101;
/// DRAGDROP_E_INVALIDHWND。
const INVALID_HWND: u32 = 0x8004_0102;

/// CO_E_NOTINITIALIZED。
const NOT_INITIALIZED: u32 = 0x8004_01F0;
/// RPC_E_WRONG_THREAD。
const WRONG_THREAD: u32 = 0x8001_010E;

/// 先の番地を置くプロパティの名前。
const TARGET: &str = "OleDropTargetInterface";
/// COM の側の番号を置くプロパティの名前。
pub(crate) const ENDPOINT: &str = "OleEndPointID";

/// # 契約
/// - 拒む: アトムの番号が尽きれば `End`
/// - 後: モジュールの説明の順に調べ、ウィンドウでなければ DRAGDROP_E_INVALIDHWND、登録済みなら DRAGDROP_E_ALREADYREGISTERED。他はプロパティに置き、AddRef を呼んで S_OK @test(sake::guests dragdrop::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ComObject)) -> Result<Reply, End>)]
fn register_drag_drop(ctx: &mut Ctx<'_, '_, User>, (hwnd, target): (Hwnd, ComObject)) -> Result<Reply, End> {
    if target.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let (used, initialized) = super::needs::endpoints(ctx, |held, initialized| (held.used, initialized));
    if !used {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return Ok(Reply::Return(E_OUTOFMEMORY));
    }
    if hwnd.0 == crate::desktop::DESKTOP {
        return Ok(Reply::Return(ALREADY_REGISTERED));
    }
    if ctx.dll().windows.get(&hwnd).is_none() {
        return Ok(Reply::Return(INVALID_HWND));
    }
    if super::props::named(ctx, hwnd, TARGET).is_some() {
        return Ok(Reply::Return(ALREADY_REGISTERED));
    }
    if !initialized {
        return series::methods(ctx, vec![Call::add_ref(target.0), Call::release(target.0)], NOT_INITIALIZED);
    }
    let thread = ctx.thread();
    let serial = super::needs::endpoints(ctx, |held, _| held.open(thread, target.0));
    super::props::attach(ctx, hwnd, TARGET, target.0)?;
    super::props::attach(ctx, hwnd, ENDPOINT, serial)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    call(ctx, target.0, Method::Keep, Vec::new(), Then::Value(S_OK))
}

/// # 契約
/// - 後: ウィンドウでなければ DRAGDROP_E_INVALIDHWND、登録していなければ DRAGDROP_E_NOTREGISTERED。切り離した登録は COM を初期化していないスレッドに RPC_E_WRONG_THREAD。他はプロパティを外し、切り離していなければ Release を呼んで S_OK @test(sake::guests dragdrop::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn revoke_drag_drop(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if ctx.dll().windows.get(&hwnd).is_none() {
        return Ok(Reply::Return(INVALID_HWND));
    }
    if super::props::named(ctx, hwnd, TARGET).is_none() {
        return Ok(Reply::Return(NOT_REGISTERED));
    }
    let serial = super::props::named(ctx, hwnd, ENDPOINT).absent(Absent::NotFound, 0);
    let (held, initialized) = super::needs::endpoints(ctx, |held, initialized| (held.close(serial), initialized));
    ctx.set_last_error(WinError::SUCCESS)?;
    if held.is_none() && !initialized {
        return Ok(Reply::Return(WRONG_THREAD));
    }
    super::props::detach(ctx, hwnd, TARGET);
    super::props::detach(ctx, hwnd, ENDPOINT);
    match held {
        Some(target) => call(ctx, target, Method::Release, Vec::new(), Then::Value(S_OK)),
        None => Ok(Reply::Return(S_OK)),
    }
}
