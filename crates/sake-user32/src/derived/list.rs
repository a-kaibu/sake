//! LISTBOX の手続きを受け継いだウィンドウ (体験版 c02c の TNewCheckListBox): 高さの違う行を親に描かせ、文字を持つ一覧。
//!
//! 項目の無いものは guest/stdctl.golden、項目のあるものと見えるものは日本語版 Windows 実機 (808) の guest/wizlist.ja-golden:
//! - LB_ADDSTRING は最後のエラーを 0 にし、親に WM_MEASUREITEM で高さを尋ね、番号を返す。itemWidth は Windows が書かない値、itemData は
//!   0 でない (実行ごとに違う) 番地。行は上から隙間なく並ぶ。
//! - 数・選択・文字・データ・長方形・高さの答えは最後のエラーを変えない。無い番号の LB_GETTEXTLEN は -1。
//! - LB_RESETCONTENT は、項目があれば後ろから WM_DELETEITEM を親に送り、最後のエラーは ERROR_NO_SCROLLBARS。項目のある一覧の
//!   WM_NCDESTROY も後ろから WM_DELETEITEM を送る。
//! - 描き方と選択とフォーカスは [`draw`]。

mod draw;
mod note;

pub(crate) use self::note::{Note, bytes as note_bytes, measured};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use self::note::items;

use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::retrieve::WM_NCHITTEST;
use super::super::defproc::{WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW, def_window_proc_a};
use super::super::input::{WM_KEYUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::retrieve::WM_PAINT;
use super::super::seq::{self, Done, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Hwnd, Role};
use super::uistate::WM_QUERYUISTATE;
use super::{Creation, Derived, LIST_BOX_PROC, WM_UPDATEUISTATE};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL | WS_TABSTOP | LBS_NOINTEGRALHEIGHT | LBS_HASSTRINGS |
/// LBS_OWNERDRAWVARIABLE | LBS_NOTIFY)。
const MEASURED_STYLE: u32 = 0x4431_0161;
/// 測った拡張の様式: 0 と WS_EX_CLIENTEDGE。
const MEASURED_EX_STYLES: [u32; 2] = [0, 0x0000_0200];
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
const WS_HSCROLL: u32 = 0x0010_0000;
/// DLGC_WANTARROWS | DLGC_WANTCHARS。
const DIALOG_CODE: u32 = 0x0081;
/// 項目の無い一覧の、項目の高さ。
const EMPTY_HEIGHT: u32 = 16;
/// LB_ERR。
const LB_ERR: u32 = u32::MAX;
/// EM_SETSEL (VCL がフォーカスを得たどのコントロールにも送る。一覧は知らない)。
const EM_SETSEL: u32 = 0x00B1;
/// LB_ADDSTRING。
const LB_ADDSTRING: u32 = 0x0180;
/// LB_RESETCONTENT。
const LB_RESETCONTENT: u32 = 0x0184;
/// LB_SETCURSEL。
const LB_SETCURSEL: u32 = 0x0186;
/// LB_GETCURSEL。
const LB_GETCURSEL: u32 = 0x0188;
/// LB_GETTEXT。
const LB_GETTEXT: u32 = 0x0189;
/// LB_GETTEXTLEN。
const LB_GETTEXTLEN: u32 = 0x018A;
/// LB_GETCOUNT。
const LB_GETCOUNT: u32 = 0x018B;
/// LB_GETTOPINDEX。
const LB_GETTOPINDEX: u32 = 0x018E;
/// LB_SETTOPINDEX。
const LB_SETTOPINDEX: u32 = 0x0197;
/// LB_GETITEMRECT。
const LB_GETITEMRECT: u32 = 0x0198;
/// LB_GETITEMDATA。
const LB_GETITEMDATA: u32 = 0x0199;
/// LB_GETITEMHEIGHT。
const LB_GETITEMHEIGHT: u32 = 0x01A1;

/// 一覧の項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Entry {
    /// 文字。
    #[save(1)]
    text: Vec<u8>,
    /// 高さ。
    #[save(2)]
    height: u32,
}

/// 一覧の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Items {
    /// WM_SETFONT のフォント。
    #[save(1)]
    font: u32,
    /// 項目 (上から)。
    #[save(2)]
    entries: Vec<Entry>,
    /// 選んだ項目。
    #[save(3)]
    selected: Option<u32>,
    /// WM_SETFOCUS を受け、まだ WM_KILLFOCUS を受けていないか (選んだ項目にフォーカスの印がある)。
    #[save(4)]
    focused: bool,
}

impl Items {
    /// 項目の文字 (上から) と、選んだ項目か。
    pub(crate) fn choices(&self) -> impl Iterator<Item = (&[u8], bool)> {
        (0u32..).zip(&self.entries).map(|(at, entry)| (&entry.text[..], self.selected == Some(at)))
    }

    /// 番号 `index` の項目。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `None`
    /// - 後: その項目 @test(sake::wizard wizlist_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Entry>)]
    fn entry(&self, index: u32) -> Option<&Entry> {
        self.entries.get(usize::try_from(index).ok()?)
    }

    /// 番号 `index` の項目の、上端と下端。
    ///
    /// # 契約
    /// - 拒む: 無い番号と、31 ビットに収まらない高さは `None`
    /// - 後: 前の項目の高さの和と、それに自分の高さを足した所 @test(sake::wizard wizlist_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<(i32, i32)>)]
    fn span(&self, index: u32) -> Option<(i32, i32)> {
        let at = usize::try_from(index).ok()?;
        let entry = self.entries.get(at)?;
        let top = tall(self.entries.get(..at)?)?;
        Some((top, top.checked_add(i32::try_from(entry.height).ok()?)?))
    }
}

/// 項目 `entries` の高さの和。
///
/// # 契約
/// - 拒む: 31 ビットに収まらない和は `None`
/// - 後: 高さの和 @test(sake::wizard wizlist_matches_japanese_windows)
#[flux_rs::spec(fn(&[Entry]) -> Option<i32>)]
fn tall(entries: &[Entry]) -> Option<i32> {
    entries.iter().try_fold(0i32, |sum, entry| sum.checked_add(i32::try_from(entry.height).ok()?))
}

/// 作り方 `creation` の一覧の始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: フォントも項目も無い一覧 @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::wizard wizlist_matches_japanese_windows)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) fn created(creation: Creation) -> Option<Derived> {
    (creation.style == MEASURED_STYLE && MEASURED_EX_STYLES.contains(&creation.ex_style)).then(|| Derived::ListBox(Items::default()))
}

/// 項目が全て入る一覧の WM_SIZE が外す棒: 縦があれば縦、無くて横があれば横。
///
/// # 契約
/// - 拒む: 棒の無い様式は `None`
/// - 後: 棒を一つ外した様式 @kani(user_empty_list_bars)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを下ろすだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn without_bar(style: u32) -> Option<u32> {
    if style & WS_VSCROLL != 0 {
        Some(style & !WS_VSCROLL)
    } else if style & WS_HSCROLL != 0 {
        Some(style & !WS_HSCROLL)
    } else {
        None
    }
}

/// 項目によらずに決まるメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: 始めの位置の答えは 0、WM_GETDLGCODE は 0x81、WM_CREATE は 1、WM_MOVE・EM_SETSEL と破棄のメッセージは 0 @kani(user_empty_list_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub(super) const fn answer(message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_CREATE, _, _) => Some(1),
        (WM_MOVE | WM_DESTROY | WM_UAHDESTROYWINDOW | EM_SETSEL, _, _) | (LB_GETTOPINDEX | LB_SETTOPINDEX, 0, 0) => Some(0),
        (WM_GETDLGCODE, 0, 0) => Some(DIALOG_CODE),
        _ => None,
    }
}

/// 一覧 `items` の、項目を問うメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージと、測っていない無い番号は `None`
/// - 後: 数、選んだ番号 (無ければ -1)、文字のバイト数 (無い番号は -1)、データ (0)、高さ (項目の無い一覧の 0 は 16) @test(sake::wizard wizlist_matches_japanese_windows) @test(sake::guests stdctl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&Items, u32, u32, u32) -> Option<u32>)]
fn asked(items: &Items, message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (LB_GETCOUNT, 0, 0) => u32::try_from(items.entries.len()).ok(),
        (LB_GETCURSEL, 0, 0) => Some(items.selected.absent(Absent::Unset, LB_ERR)),
        (LB_GETTEXTLEN, index, 0) => items.entry(index).map(|entry| u32::try_from(entry.text.len()).ok()).absent(Absent::NotFound, Some(LB_ERR)),
        (LB_GETITEMDATA, index, 0) => items.entry(index).map(|_| 0),
        (LB_GETITEMHEIGHT, 0, 0) if items.entries.is_empty() => Some(EMPTY_HEIGHT),
        (LB_GETITEMHEIGHT, index, 0) => items.entry(index).map(|entry| entry.height),
        _ => None,
    }
}

/// 一覧の状態を替える。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: `change` を呼んだ状態 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn change<F: FnOnce(&mut Items)>(user: &mut User, hwnd: Hwnd, change: F) -> Result<(), End> {
    let window = user.windows.get_mut(hwnd).ok_or(state("一覧のウィンドウが無い"))?;
    let Role::Derived(derived) = &mut window.role else { return Err(state("一覧の状態が無い")) };
    let Derived::ListBox(items) = derived.as_mut() else { return Err(state("一覧でないコントロール")) };
    change(items);
    Ok(())
}

/// 測っていない一覧のメッセージを断る。
///
/// # 契約
/// - 後: UnmeasuredDerivedMessage @test(sake::wizard wizlist_matches_japanese_windows)
fn unmeasured() -> End {
    unsupported(LIST_BOX_PROC, User32Case::UnmeasuredDerivedMessage)
}

/// 一覧 `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反、測っていないメッセージ、見えていて項目を足すか空にすること、入り切らない項目なら `End`
/// - 後: [`answer`] と [`asked`] の答えと、このファイルの頭の規則。WM_SIZE は、要らない棒を一つ外し ([`without_bar`])、枠を変える列の中の WM_SIZE が残りを外す。WM_NCCALCSIZE は既定の処理の後で、WM_SETFONT はフォントを覚えた後で、最後のエラーを 0 にする。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後か、列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    let list = items(ctx.dll(), hwnd)?;
    if let Some(value) = answer(message, wparam, lparam).or_else(|| asked(list, message, wparam, lparam)) {
        return Ok(Reply::Return(value));
    }
    match message {
        WM_NCCALCSIZE => {
            if wparam == 0 {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))
        }
        WM_SIZE => {
            let style = ctx.dll().window(hwnd.0).map(|window| window.style).absent(Absent::NotFound, 0);
            let Some(style) = without_bar(style).filter(|_| list.entries.is_empty()) else {
                return if fits(ctx.dll(), hwnd)? { Ok(Reply::Return(0)) } else { Err(unmeasured()) };
            };
            let steps = super::edges::restyle_steps(ctx, hwnd, style)?;
            run(ctx, steps, 0)
        }
        WM_GETFONT => Ok(Reply::Return(list.font)),
        WM_SETFONT => {
            change(ctx.dll_mut(), hwnd, |items| items.font = wparam)?;
            ctx.fail(WinError::SUCCESS, 0)
        }
        LB_ADDSTRING if wparam == 0 => add(ctx, hwnd, lparam),
        LB_RESETCONTENT if (wparam, lparam) == (0, 0) => reset(ctx, hwnd),
        LB_GETTEXT => {
            let mut text = list.entry(wparam).ok_or_else(unmeasured)?.text.clone();
            let length = u32::try_from(text.len()).map_err(|_| unmeasured())?;
            text.push(0);
            write(ctx, lparam, &text, length)
        }
        LB_GETITEMRECT => {
            let (top, bottom) = list.span(wparam).ok_or_else(unmeasured)?;
            let right = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().0.cast_signed();
            write(ctx, lparam, &super::super::Rect { left: 0, top, right, bottom }.bytes(), 1)
        }
        LB_SETCURSEL if lparam == 0 => draw::select(ctx, hwnd, wparam),
        WM_SETFOCUS => draw::focus(ctx, hwnd, true),
        WM_KILLFOCUS => draw::focus(ctx, hwnd, false),
        WM_PAINT => draw::paint(ctx, hwnd),
        WM_NCDESTROY => {
            let steps = deletions(ctx.dll(), hwnd)?;
            run(ctx, steps, 0)
        }
        WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_UPDATEUISTATE | WM_QUERYUISTATE | WM_NCPAINT | WM_ERASEBKGND | WM_SHOWWINDOW | WM_IME_SETCONTEXT | WM_KEYUP | WM_NCHITTEST => {
            def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))
        }
        _ => Err(unmeasured()),
    }
}

/// 段 `steps` を送り、終われば `value` を返す。
///
/// # 契約
/// - 拒む: [`seq::run`] の拒むもの
/// - 後: 段の列を始める @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: 答えはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Vec<Step>, u32) -> Result<Reply, End>)]
fn run(ctx: &mut Ctx<'_, '_, User>, steps: Vec<Step>, value: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(value))
}

/// 答えの中身 `bytes` をゲストの番地 `to` に書いて `value` を返す。
///
/// # 契約
/// - 拒む: 台帳の外のページなら `End`
/// - 後: 書いて `value`。書けなければ access violation @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, &[u8], u32) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, to: u32, bytes: &[u8], value: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(Va::new(to), bytes)? {
        Ok(()) => Reply::Return(value),
        Err(reply) => reply,
    })
}

/// 項目が全て一覧 `hwnd` のクライアントに入るか。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反、31 ビットに収まらない高さは `End`
/// - 後: 高さの和がクライアントの高さ以下なら真 @test(sake::wizard wizlist_matches_japanese_windows)
fn fits(user: &User, hwnd: Hwnd) -> Result<bool, End> {
    let room = user.window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().1;
    Ok(tall(&items(user, hwnd)?.entries).ok_or_else(unmeasured)?.cast_unsigned() <= room)
}

/// 文字 `text` の項目を終わりに足す。
///
/// # 契約
/// - 拒む: 見えている一覧、数え切れない項目、長すぎる文字なら `End`
/// - 後: 項目を足し、最後のエラーを 0 にし、親に高さを尋ねる列を始めて番号を返す。読めなければ access violation @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を足した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, text: u32) -> Result<Reply, End> {
    let index = u16::try_from(items(ctx.dll(), hwnd)?.entries.len()).map_err(|_| unmeasured())?;
    if super::super::family::shown(ctx.dll(), hwnd) || text == 0 {
        return Err(unmeasured());
    }
    let entry = match super::super::control::messages::control_text(ctx, LIST_BOX_PROC, text)? {
        Ok(text) => Entry { text, height: 0 },
        Err(reply) => return Ok(reply),
    };
    change(ctx.dll_mut(), hwnd, |items| items.entries.push(entry))?;
    let steps = vec![Step::Succeed, note::step(ctx.dll(), Note::Measure { list: hwnd, item: u32::from(index), data: text })?];
    run(ctx, steps, u32::from(index))
}

/// 項目を後ろから消すと親に知らせる段。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反
/// - 後: 項目ごとの WM_DELETEITEM の段 @test(sake::wizard wizlist_matches_japanese_windows)
fn deletions(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let count = u32::try_from(items(user, hwnd)?.entries.len()).map_err(|_| unmeasured())?;
    (0..count).rev().map(|item| note::step(user, Note::Delete { list: hwnd, item })).collect()
}

/// 一覧を空にする。
///
/// # 契約
/// - 拒む: 項目のある見えている一覧なら `End`
/// - 後: 項目が無ければ何も変えずに 0。あれば空にし、[`deletions`] の列を始めて 0 を返し、最後のエラーは ERROR_NO_SCROLLBARS @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 空にした後で止まる
fn reset(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    if items(ctx.dll(), hwnd)?.entries.is_empty() {
        return Ok(Reply::Return(0));
    }
    if super::super::family::shown(ctx.dll(), hwnd) {
        return Err(unmeasured());
    }
    let mut steps = deletions(ctx.dll(), hwnd)?;
    steps.push(Step::Error(WinError::NO_SCROLLBARS));
    change(ctx.dll_mut(), hwnd, |items| {
        items.entries = Vec::new();
        items.selected = None;
    })?;
    run(ctx, steps, 0)
}

#[cfg(kani)]
mod proofs;
