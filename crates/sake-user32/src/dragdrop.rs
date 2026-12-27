//! ドラッグして落とす先の登録 (ole32 の `RegisterDragDrop`・`RevokeDragDrop`)。
//!
//! Windows 実機 (guest/dragdrop.golden) で測った。登録はウィンドウのプロパティ `OleDropTargetInterface` に先の番地を置き、
//! 先の AddRef を呼ぶ。取り消しはプロパティを外して Release を呼ぶ。
//!
//! 二つはウィンドウを持つ user32 の状態を使うので、ole32 の二つ目の葉の DLL としてここに定める。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::args::{ComObject, Hwnd};
use sake::win::callback::Then;
use sake::win::ctx::Ctx;
use sake::win::ole32::object::{Method, call};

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

/// 先の番地を置くプロパティの名前。
const TARGET: &str = "OleDropTargetInterface";

/// # 契約
/// - 拒む: アトムの番号が尽きれば `End`
/// - 後: OLE を初期化していなければ E_OUTOFMEMORY、先が NULL なら E_INVALIDARG、ウィンドウでなければ DRAGDROP_E_INVALIDHWND、登録済みなら DRAGDROP_E_ALREADYREGISTERED。他はプロパティに置き、AddRef を呼んで S_OK @test(sake::guests dragdrop::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ComObject)) -> Result<Reply, End>)]
fn register_drag_drop(ctx: &mut Ctx<'_, '_, User>, (hwnd, target): (Hwnd, ComObject)) -> Result<Reply, End> {
    if !super::needs::ole_initialized(ctx) {
        return Ok(Reply::Return(E_OUTOFMEMORY));
    }
    if target.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if ctx.dll().windows.get(&hwnd).is_none() {
        return Ok(Reply::Return(INVALID_HWND));
    }
    if super::props::named(ctx, hwnd, TARGET).is_some() {
        return Ok(Reply::Return(ALREADY_REGISTERED));
    }
    super::props::attach(ctx, hwnd, TARGET, target.0)?;
    call(ctx, target.0, Method::Keep, Vec::new(), Then::Value(S_OK))
}

/// # 契約
/// - 後: ウィンドウでなければ DRAGDROP_E_INVALIDHWND、登録していなければ DRAGDROP_E_NOTREGISTERED。他はプロパティを外し、Release を呼んで S_OK @test(sake::guests dragdrop::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn revoke_drag_drop(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if ctx.dll().windows.get(&hwnd).is_none() {
        return Ok(Reply::Return(INVALID_HWND));
    }
    match super::props::detach(ctx, hwnd, TARGET) {
        Some(target) => call(ctx, target, Method::Release, Vec::new(), Then::Value(S_OK)),
        None => Ok(Reply::Return(NOT_REGISTERED)),
    }
}
