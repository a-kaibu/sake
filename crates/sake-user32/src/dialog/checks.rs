//! ダイアログの項目の数とチェックの関数 (SetDlgItemInt・GetDlgItemInt・CheckDlgButton・CheckRadioButton・IsDlgButtonChecked) 。どれも番号の子へメッセージを送る。Windows 実機の答えと送る
//! メッセージは guest/dlgitem.golden。

use crate::seq::Words;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE};
use sake::win::args::Number;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_user32_core::dialog::number::{number, spelled};

use super::super::{Hwnd, User};
use super::items::item;
use crate::api::{own_window_or_fail, send, window_or_fail};
use crate::seq::{self, Done, Step};
use crate::then::UserThen;
use crate::Family;

/// 項目の数とチェックの関数。
pub static APIS: [Api; 5] = [
    row!(User32, "SetDlgItemInt", portable set_dlg_item_int),
    row!(User32, "GetDlgItemInt", portable get_dlg_item_int),
    row!(User32, "CheckDlgButton", check_dlg_button),
    row!(User32, "CheckRadioButton", check_radio_button),
    row!(User32, "IsDlgButtonChecked", is_dlg_button_checked),
];

/// WM_SETTEXT。
const WM_SETTEXT: u32 = 0x000C;
/// WM_GETTEXT。
const WM_GETTEXT: u32 = 0x000D;
/// BM_GETCHECK。
const BM_GETCHECK: u32 = 0x00F0;
/// BM_SETCHECK。
const BM_SETCHECK: u32 = 0x00F1;
/// GetDlgItemInt が項目の文字を受ける入れ物の大きさ。
const NUMBER_TEXT: u16 = 94;

/// 親 `hwnd` の番号 `id` の、呼んだスレッドの子。無ければ `value` を返す答え。
///
/// # 契約
/// - 拒む: 別のスレッドの子なら `Unsupported`
/// - 後: [`item`] の子 @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32), u32) -> Result<Result<Hwnd, Reply>, End>)]
fn own_item(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, id): (u32, u32), value: u32) -> Result<Result<Hwnd, Reply>, End> {
    let child = match item(ctx, hwnd, id, value)? {
        Ok(child) => child,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(own_window_or_fail(ctx, api, child.0)?.map(|()| child))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 10 進の文字列を子へ WM_SETTEXT で送り TRUE。無い子は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number, Number)) -> Result<Reply, End>)]
fn set_dlg_item_int(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, value, signed): (Hwnd, Number, Number, Number)) -> Result<Reply, End> {
    let child = match own_item(ctx, "SetDlgItemInt", (hwnd.0, id.0), FALSE)? {
        Ok(child) => child,
        Err(reply) => return Ok(reply),
    };
    let (negative, digits) = spelled(value.0, signed.0 != 0);
    let mut bytes = format!("{}{digits}", if negative { "-" } else { "" }).into_bytes();
    bytes.push(0);
    send(ctx, child, WM_SETTEXT, Arg::Value(0), Arg::Block(bytes), Then::Value(TRUE))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子があれば最後のエラーを 0 にして WM_GETTEXT (大きさ 94) を送り、戻った文字の数を返す ([`int_returned`])。無い子は翻訳できた印を FALSE にして 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Va, Number)) -> Result<Reply, End>)]
fn get_dlg_item_int(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, translated, signed): (Hwnd, Number, Va, Number)) -> Result<Reply, End> {
    let child = match own_item(ctx, "GetDlgItemInt", (hwnd.0, id.0), 0)? {
        Ok(child) => child,
        Err(reply) => {
            if translated.get() != 0
                && let Err(fault) = ctx.write_or_raise(translated, &FALSE.to_le_bytes())?
            {
                return Ok(fault);
            }
            return Ok(reply);
        }
    };
    // 子があれば最後のエラーを 0 にする (guest/dlgitem.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    let then = UserThen::DialogInt { translated, signed: signed.0 != 0 }.then();
    send(ctx, child, WM_GETTEXT, Arg::Value(NUMBER_TEXT.into()), Arg::Block(vec![0; NUMBER_TEXT.into()]), then)
}

/// GetDlgItemInt の WM_GETTEXT が戻り、入れ物の中身が `text` だった後。
///
/// # 契約
/// - 後: [`number`] の値を返し、読み切れた印を書く。印の番地が NULL なら書かない @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, bool), &[u8]) -> Result<Reply, End>)]
pub(crate) fn int_returned(ctx: &mut Ctx<'_, '_, User>, (translated, signed): (Va, bool), text: &[u8]) -> Result<Reply, End> {
    let (value, whole) = number(text, signed);
    if translated.get() != 0
        && let Err(fault) = ctx.write_or_raise(translated, &u32::from(whole).to_le_bytes())?
    {
        return Ok(fault);
    }
    Ok(Reply::Return(value))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子へ BM_SETCHECK を送り TRUE。無い子は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number)) -> Result<Reply, End>)]
fn check_dlg_button(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, check): (Hwnd, Number, Number)) -> Result<Reply, End> {
    match own_item(ctx, "CheckDlgButton", (hwnd.0, id.0), FALSE)? {
        Ok(child) => send(ctx, child, BM_SETCHECK, Arg::Value(check.0), Arg::Value(0), Then::Value(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 別のスレッドの子なら `Unsupported`
/// - 後: 番号が `first` 以上 `last` 以下の子へ、子の並びの順に BM_SETCHECK (番号が `check` なら 1、他は 0) を送り TRUE。無い親は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number, Number)) -> Result<Reply, End>)]
fn check_radio_button(ctx: &mut Ctx<'_, '_, User>, (hwnd, first, last, check): (Hwnd, Number, Number, Number)) -> Result<Reply, End> {
    let children = match window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window.children.clone(),
        Err(reply) => return Ok(reply),
    };
    let ids = first.0.cast_signed()..=last.0.cast_signed();
    // 送る順は番号の順でなく子の並び (作った順。guest/dlgitem.golden)。
    let items: Vec<(i32, Hwnd)> = children
        .into_iter()
        .filter_map(|child| {
            let Family::Child { id, .. } = ctx.dll().window(child.0)?.family else { return None };
            ids.contains(&id.cast_signed()).then_some((id.cast_signed(), child))
        })
        .collect();
    let mut steps = Vec::with_capacity(items.len());
    for (id, child) in items {
        if let Err(reply) = own_window_or_fail(ctx, "CheckRadioButton", child.0)? {
            return Ok(reply);
        }
        steps.push(Step::tell(child, Words { message: BM_SETCHECK, wparam: u32::from(id == check.0.cast_signed()), lparam: 0 }));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子の BM_GETCHECK の答え。無い子は 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number)) -> Result<Reply, End>)]
fn is_dlg_button_checked(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, Number)) -> Result<Reply, End> {
    match own_item(ctx, "IsDlgButtonChecked", (hwnd.0, id.0), 0)? {
        Ok(child) => send(ctx, child, BM_GETCHECK, Arg::Value(0), Arg::Value(0), Then::Result),
        Err(reply) => Ok(reply),
    }
}
