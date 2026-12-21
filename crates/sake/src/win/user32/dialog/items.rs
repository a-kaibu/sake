//! ダイアログの項目の関数 (GetDlgItem・SetDlgItemTextA・GetDlgItemTextA・SendDlgItemMessageA) と単位の関数 (MapDialogRect・GetDialogBaseUnits)。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::Reply;
use super::super::{Hwnd, Rect};
use super::{SYSTEM_BASE_UNITS, child_by_id, modal, to_pixels};

/// ダイアログの項目と単位の関数。
pub static APIS: [Api; 6] = [
    api!(User32, "GetDlgItem", get_dlg_item),
    api!(User32, "SetDlgItemTextA", set_dlg_item_text_a),
    api!(User32, "GetDlgItemTextA", get_dlg_item_text_a),
    api!(User32, "SendDlgItemMessageA", send_dlg_item_message_a),
    api!(User32, "MapDialogRect", map_dialog_rect),
    api!(User32, "GetDialogBaseUnits", get_dialog_base_units),
];

/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 番号 `id` の子。無ければ ERROR_CONTROL_ID_NOT_FOUND、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_dlg_item(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => Ok(Reply::Return(child.0)),
        Err(reply) => Ok(reply),
    }
}

/// 親 `hwnd` の番号 `id` の子。無ければ最後のエラーを書いて `value` を返す答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書く kome の失敗なら `End`
/// - 後: 子。無い親は ERROR_INVALID_WINDOW_HANDLE、無い番号は ERROR_CONTROL_ID_NOT_FOUND で `value` を返す答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, u32) -> Result<Result<Hwnd, Reply>, End>)]
fn item(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, id: u32, value: u32) -> Result<Result<Hwnd, Reply>, End> {
    if let Err(reply) = super::super::api::window_or_fail(ctx, hwnd, value)? {
        return Ok(Err(reply));
    }
    match child_by_id(ctx.dll(), Hwnd(hwnd), id) {
        Some(child) => Ok(Ok(child)),
        None => Ok(Err(ctx.fail(WinError::CONTROL_ID_NOT_FOUND, value)?)),
    }
}

/// # 契約
/// - 拒む: SetWindowTextA の拒むもの
/// - 後: 子があれば最後のエラーを 0 にして WM_SETTEXT を送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, text): (u32, u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, FALSE)? {
        Ok(child) => {
            // 子があれば最後のエラーを 0 にする (Windows 実機 guest/dialog.golden の settext.error)。
            ctx.set_last_error(WinError::SUCCESS)?;
            super::super::msg::set_window_text_a(ctx, (child.0, text))
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: GetWindowTextA の拒むもの
/// - 後: 子の GetWindowTextA の答え。無い子は入れ物の先頭を 0 にし (大きさが 0 でなければ)、ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物の先頭か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, buffer, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => super::super::wintext::get_window_text_a(ctx, (child.0, buffer, size)),
        Err(reply) => {
            if size != 0
                && let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_raise(at)?
            {
                return Ok(fault);
            }
            Ok(reply)
        }
    }
}

/// # 契約
/// - 拒む: SendMessageA の拒むもの
/// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn send_dlg_item_message_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, message, wparam, lparam): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => super::super::msg::send_message_a(ctx, (child.0, message, wparam, lparam)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: ダイアログでないウィンドウなら `End`
/// - 後: RECT の四つを基準の単位で画素にして書き ([`to_pixels`] の左右と上下)、TRUE。読み書きできなければ access violation @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか RECT を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn map_dialog_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if let Err(reply) = super::super::api::window_or_fail(ctx, hwnd, FALSE)? {
        return Ok(reply);
    }
    let units = modal(ctx.dll(), Hwnd(hwnd)).map(|modal| modal.units).ok_or(unsupported("MapDialogRect", User32Case::MapNonDialog))?;
    let bytes = match abi::read_value::<[u8; 16]>(ctx.core().process, ctx.env(), Va::new(rect)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let given = Rect::from_bytes(bytes);
    let [left, top, right, bottom] = to_pixels([given.left, given.top, given.right, given.bottom], units);
    let mapped = Rect { left, top, right, bottom };
    if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &mapped.bytes()).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 系の書体の基準の単位 0x00100008 (縦 16、横 8。Windows 実機 guest/dialog.golden の base.units) @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
const fn get_dialog_base_units(_: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(SYSTEM_BASE_UNITS))
}
