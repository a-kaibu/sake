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

/// 文字 `text` (終わりの 0 まで) を GetDlgItemInt が読んだ値と、読み切れた印。先の空白 (タブは含まない) を飛ばし、`signed` なら続く
/// '-' の一つごとに符号を反転して ('+' は数字でない字)、数字でない字で止まる。止まった先に字があれば、そこまでの値で印は偽。数字が
/// 無ければ (0, 偽)。`signed` なら絶対値は 2147483647 まで、そうでなければ 4294967295 までで、超えれば (0, 偽)。ただし
/// -2147483648 は (0x80000000, 偽) (Windows 実機 guest/dlgitem.golden)。
///
/// # 契約
/// - 後: 値の 32 ビット (負の数は 2 の補数) と、文字の全てが数だったか @kani(user_dialog_item_number) @test(sake::guests dlgitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの並びでも (読むだけ)
#[flux_rs::spec(fn(&[u8], bool) -> (u32, bool))]
fn number(text: &[u8], signed: bool) -> (u32, bool) {
    const FAILED: (u32, bool) = (0, false);
    let mut rest = text;
    // 切れ端の並びの型は Flux が受けないので、先頭を split_first で分ける。
    while let Some((b' ', tail)) = rest.split_first() {
        rest = tail;
    }
    let mut negative = false;
    while signed && let Some((b'-', tail)) = rest.split_first() {
        negative = !negative;
        rest = tail;
    }
    let mut value = 0_u32;
    let mut digits = false;
    while let Some((digit @ b'0'..=b'9', tail)) = rest.split_first() {
        let Some(next) = value.checked_mul(10).and_then(|tens| tens.checked_add(u32::from(digit.saturating_sub(b'0')))) else { return FAILED };
        value = next;
        digits = true;
        rest = tail;
    }
    let whole = digits && matches!(rest.first(), None | Some(0));
    if signed && value > i32::MAX.unsigned_abs() {
        return if negative && value == i32::MIN.unsigned_abs() { (value, false) } else { FAILED };
    }
    (if negative { value.wrapping_neg() } else { value }, whole)
}

/// SetDlgItemInt が項目へ書く数の、'-' を付けるかと数字の値。符号付きの -2147483648 は "-0" (Windows 実機 guest/dlgitem.golden)。
///
/// # 契約
/// - 後: '-' の印と、続けて 10 進で書く値 @kani(user_dialog_item_spelling) @test(sake::guests dlgitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (分けるだけ)
#[flux_rs::spec(fn(u32, bool) -> (bool, u32))]
const fn spelled(value: u32, signed: bool) -> (bool, u32) {
    let negative = signed && value.cast_signed() < 0;
    let digits = if value.cast_signed() == i32::MIN && signed {
        0
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    };
    (negative, digits)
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
    let (negative, digits) = spelled(value.0, signed.0 != 0);
    let mut bytes = format!("{}{digits}", if negative { "-" } else { "" }).into_bytes();
    bytes.push(0);
    send(ctx, child, WM_SETTEXT, Arg::Value(0), Arg::Block(bytes), Then::Value(TRUE))
}

/// # 契約
/// - 拒む: [`own_item`] の拒むもの
/// - 後: 子があれば最後のエラーを 0 にして WM_GETTEXT (大きさ 94) を送り、戻った文字の数を返す ([`int_returned`])。無い子は翻訳できた印を FALSE にして 0 @test(sake::guests dlgitem::the_default_host_matches_windows)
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
    // 子があれば最後のエラーを 0 にする (guest/dlgitem.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    let then = UserThen::DialogInt { translated, signed: signed.0 != 0 }.then();
    send(ctx, child, WM_GETTEXT, Arg::Value(NUMBER_TEXT.into()), Arg::Block(vec![0; NUMBER_TEXT.into()]), then)
}

/// GetDlgItemInt の WM_GETTEXT が戻り、入れ物の中身が `text` だった後。
///
/// # 契約
/// - 後: [`number`] の値を返し、読み切れた印を書く。印の番地が NULL なら書かない @test(sake::guests dlgitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を書く途中で止まる
///
/// 篩型で絞らない: 中身はどの並びでも (読むだけ)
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
/// - 後: 番号が `first` 以上 `last` 以下の子へ、子の並びの順に BM_SETCHECK (番号が `check` なら 1、他は 0) を送り TRUE。無い親は FALSE @test(sake::guests dlgitem::the_default_host_matches_windows)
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
