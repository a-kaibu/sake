//! ダイアログの項目の数とチェックの関数 (SetDlgItemInt・GetDlgItemInt・CheckDlgButton・CheckRadioButton・IsDlgButtonChecked) 。どれも番号の子へメッセージを送る。Windows 実機の答えと送る
//! メッセージは guest/dlgitem.golden。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE};
use sake::win::args::Number;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;

use super::super::{Hwnd, User};
use super::items::item;
use crate::api::{own_window_or_fail, send, window_or_fail};
use crate::seq::{self, Done, Step};
use crate::then::UserThen;
use crate::Family;

#[cfg(kani)]
mod proofs;

/// 項目の数とチェックの関数。
pub static APIS: [Api; 5] = [
    row!(User32, "SetDlgItemInt", set_dlg_item_int),
    row!(User32, "GetDlgItemInt", get_dlg_item_int),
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
const NUMBER_TEXT: u32 = 30;

/// 文字 `text` (終わりの 0 まで) の数。`signed` なら符号を受けて 32 ビットの符号付きの範囲、そうでなければ符号無しの範囲。
/// 先の空白を飛ばし、数字でない字で止まる。数字が無いか範囲を超えれば `None`。
///
/// # 契約
/// - 拒む: 数字の無い文字と範囲を超える数は `None`
/// - 後: 値の 32 ビット (負の数は 2 の補数) @kani(user_dialog_item_number) @test(sake::guests dlgitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの並びでも (読むだけ)
#[flux_rs::spec(fn(&[u8], bool) -> Option<u32>)]
fn number(text: &[u8], signed: bool) -> Option<u32> {
    let mut rest = text;
    while let [b' ' | b'\t', tail @ ..] = rest {
        rest = tail;
    }
    let negative = match rest {
        [sign @ (b'-' | b'+'), tail @ ..] if signed => {
            rest = tail;
            *sign == b'-'
        }
        _ => false,
    };
    let mut value = 0_u32;
    let mut digits = false;
    while let [digit @ b'0'..=b'9', tail @ ..] = rest {
        value = value.checked_mul(10)?.checked_add(u32::from(digit.saturating_sub(b'0')))?;
        digits = true;
        rest = tail;
    }
    let limit = match (signed, negative) {
        (false, _) => u32::MAX,
        (true, false) => i32::MAX.unsigned_abs(),
        (true, true) => i32::MIN.unsigned_abs(),
    };
    if !digits || value > limit {
        return None;
    }
    Some(if negative { value.wrapping_neg() } else { value })
}

/// 親 `hwnd` の番号 `id` の、呼んだスレッドの子。無ければ `value` を返す答え。
///
/// # 契約
/// - 拒む: 別のスレッドの子なら `Unsupported`
/// - 後: [`item`] の子 @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number, Number)) -> Result<Reply, End>)]
fn set_dlg_item_int(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, value, signed): (Hwnd, Number, Number, Number)) -> Result<Reply, End> {
    let child = match own_item(ctx, "SetDlgItemInt", (hwnd.0, id.0), FALSE)? {
        Ok(child) => child,
        Err(reply) => return Ok(reply),
    };
    let text = if signed.0 == 0 { value.0.to_string() } else { value.0.cast_signed().to_string() };
    let mut bytes = text.into_bytes();
    bytes.push(0);
    send(ctx, child, WM_SETTEXT, Arg::Value(0), Arg::Block(bytes), Then::Value(TRUE))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子へ WM_GETTEXT を送り、戻った文字の数を返す ([`int_returned`])。無い子は翻訳できた印を FALSE にして 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    let then = UserThen::DialogInt { translated, signed: signed.0 != 0 }.then();
    send(ctx, child, WM_GETTEXT, Arg::Value(NUMBER_TEXT), Arg::Block(vec![0; 30]), then)
}

/// GetDlgItemInt の WM_GETTEXT が戻り、入れ物の中身が `text` だった後。
///
/// # 契約
/// - 後: 数なら翻訳できた印を TRUE にして値、そうでなければ FALSE にして 0。印の番地が NULL なら書かない @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を書く途中で止まる
///
/// 篩型で絞らない: 中身はどの並びでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, bool), &[u8]) -> Result<Reply, End>)]
pub(crate) fn int_returned(ctx: &mut Ctx<'_, '_, User>, (translated, signed): (Va, bool), text: &[u8]) -> Result<Reply, End> {
    let value = number(text, signed);
    if translated.get() != 0
        && let Err(fault) = ctx.write_or_raise(translated, &u32::from(value.is_some()).to_le_bytes())?
    {
        return Ok(fault);
    }
    Ok(Reply::Return(value.unwrap_or(0)))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子へ BM_SETCHECK を送り TRUE。無い子は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number)) -> Result<Reply, End>)]
fn check_dlg_button(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, check): (Hwnd, Number, Number)) -> Result<Reply, End> {
    match own_item(ctx, "CheckDlgButton", (hwnd.0, id.0), FALSE)? {
        Ok(child) => send(ctx, child, BM_SETCHECK, Arg::Value(check.0), Arg::Value(0), Then::Value(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 別のスレッドの子なら `Unsupported`
/// - 後: 番号が `first` 以上 `last` 以下の子へ順に BM_SETCHECK (番号が `check` なら 1、他は 0) を送り TRUE。無い親は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 段を積むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number, Number, Number)) -> Result<Reply, End>)]
fn check_radio_button(ctx: &mut Ctx<'_, '_, User>, (hwnd, first, last, check): (Hwnd, Number, Number, Number)) -> Result<Reply, End> {
    let children = match window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window.children.clone(),
        Err(reply) => return Ok(reply),
    };
    let ids = first.0.cast_signed()..=last.0.cast_signed();
    let mut items: Vec<(i32, Hwnd)> = children
        .into_iter()
        .filter_map(|child| {
            let Family::Child { id, .. } = ctx.dll().window(child.0)?.family else { return None };
            ids.contains(&id.cast_signed()).then_some((id.cast_signed(), child))
        })
        .collect();
    items.sort_by_key(|(id, _)| *id);
    let mut steps = Vec::with_capacity(items.len());
    for (id, child) in items {
        if let Err(reply) = own_window_or_fail(ctx, "CheckRadioButton", child.0)? {
            return Ok(reply);
        }
        steps.push(Step::tell(child, BM_SETCHECK, u32::from(id == check.0.cast_signed()), 0));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子の BM_GETCHECK の答え。無い子は 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Number)) -> Result<Reply, End>)]
fn is_dlg_button_checked(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, Number)) -> Result<Reply, End> {
    match own_item(ctx, "IsDlgButtonChecked", (hwnd.0, id.0), 0)? {
        Ok(child) => send(ctx, child, BM_GETCHECK, Arg::Value(0), Arg::Value(0), Then::Result),
        Err(reply) => Ok(reply),
    }
}
