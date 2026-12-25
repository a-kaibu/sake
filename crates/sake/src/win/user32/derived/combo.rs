//! 選ぶだけの ComboBox (CBS_DROPDOWNLIST) を引き継いだウィンドウの、元の手続き。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり (体験版 b502 の Delphi の TComboBox の使う形):
//! - WM_NCCREATE が様式から WS_VSCROLL を外す。WM_CREATE は開く一覧 (ComboLBox) を作って自分へ WM_PARENTNOTIFY (番号 1000) を送り、自分の高さを
//!   フォントの tmHeight + 8 にして 0 でない値を返す。最後のエラーは 0 になる。
//! - WM_SETFONT は同じ高さの決まりで大きさを変えて 1。
//! - 一覧のメッセージ: CB_ADDSTRING は足した位置、CB_GETCOUNT は数、CB_GETCURSEL は選んだ位置 (無ければ -1)、CB_SETCURSEL は選んだ位置で、
//!   範囲の外なら -1 で選びはそのまま、CB_RESETCONTENT は 1。
//! - 文字を書き込む欄が無いので、WM_SETTEXT と CB_LIMITTEXT は ERROR_INVALID_COMBOBOX_MESSAGE で -1。WM_GETTEXTLENGTH は選んだ項目の長さ。
//! - WM_SETREDRAW は 0 を返し、TRUE なら最後のエラーを 0 にする。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::super::api::{WM_CREATE, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_SIZE};
use super::super::child::{WM_PARENTNOTIFY, WS_VSCROLL, notify, shift};
use super::super::control::{COMBO_EXTRA_HEIGHT, WM_GETFONT, WM_SETFONT, control_proc};
use super::super::control::combo::{CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_SETCURSEL};
use super::super::defproc::{WM_SETTEXT, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Done, Send, Step};
use super::super::wintext::WM_GETTEXTLENGTH;
use super::super::{Hwnd, Role};
use super::{Derived, Holder, application, holder, measured_style, text_at};

const API: &str = "ComboBoxProc";
/// CBS_DROPDOWNLIST | CBS_AUTOHSCROLL | CBS_HASSTRINGS。
const MEASURED: u32 = 0x0243;
/// WM_SETREDRAW。
const WM_SETREDRAW: u32 = 0x000B;
/// CB_LIMITTEXT・CB_RESETCONTENT。
const CB_LIMITTEXT: u32 = 0x0141;
const CB_RESETCONTENT: u32 = 0x014B;
/// 選びの無いか、範囲の外の答え (CB_ERR)。
const CB_ERR: u32 = u32::MAX;
/// 開く一覧の番号。
const LIST_ID: u32 = 1000;

/// コンボボックスの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    /// 一覧の項目 (足した順)。
    items: Vec<Vec<u8>>,
    /// 選んだ項目の位置。
    selected: Option<u32>,
    /// WM_SETFONT で覚えたフォント (0 は既定のフォント)。
    font: u32,
    /// 開く一覧のウィンドウの番号。
    pub(super) list: Hwnd,
}

/// CB_SETCURSEL: 項目の数 `count`・今の選び `selected` の一覧で `index` (-1 でない) を選んだ、(答え, 新しい選び)。
///
/// # 契約
/// - 後: 範囲の中なら `index` を選んでそれを答え、範囲の外なら -1 で選びはそのまま @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_combo_choose)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, Option<u32>, u32) -> (u32, Option<u32>))]
pub(super) const fn choose(count: u32, selected: Option<u32>, index: u32) -> (u32, Option<u32>) {
    if index < count { (index, Some(index)) } else { (CB_ERR, selected) }
}

/// コンボボックス `holder` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn state_of(user: &mut User, holder: Holder) -> Result<&mut Combo, End> {
    match user.derived.get_mut(&holder.hwnd) {
        Some(Derived::Combo(combo)) => Ok(combo),
        Some(Derived::Tab(_)) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}

/// 一覧の項目の数。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば内部の不変条件の違反
/// - 後: 項目の数
///
/// 篩型で絞らない: 項目の並びはどの長さでも (数を取るだけ)
#[flux_rs::spec(fn(&Combo) -> Result<u32, End>)]
fn count(combo: &Combo) -> Result<u32, End> {
    u32::try_from(combo.items.len()).map_err(|_| crate::win::state("コンボボックスの項目の数が 32 ビットを超えた"))
}

/// ComboBox の手続き (sake.dll の ComboBoxProc)。ダイアログの ComboBox は [`control_proc`] が受ける。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、CB_SETCURSEL の -1 なら `End`
/// - 後: 作成・枠・位置のメッセージは DefWindowProcA と同じ (WM_NCCREATE は先に WS_VSCROLL を外し、WM_CREATE は [`create`])、他は上の決まりの答え @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むか列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn combo_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    if ctx.dll().window(hwnd).is_some_and(|window| matches!(window.role, Role::Control(_))) {
        return control_proc(ctx, (hwnd, message, wparam, lparam));
    }
    let holder = holder(ctx.dll(), API, hwnd)?;
    match message {
        WM_NCCREATE => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(&holder.hwnd) {
                window.style &= !WS_VSCROLL;
            }
            def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        WM_NCCALCSIZE | WM_MOVE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_PARENTNOTIFY => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        WM_CREATE => create(ctx, holder),
        WM_SIZE => Ok(Reply::Return(0)),
        WM_SETFONT => {
            state_of(ctx.dll_mut(), holder)?.font = wparam;
            let height = super::super::needs::font_height(ctx, API, wparam)?;
            let steps = shift::heighten(ctx, holder.hwnd, height.saturating_add(COMBO_EXTRA_HEIGHT))?;
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(1))
        }
        WM_GETFONT => Ok(Reply::Return(state_of(ctx.dll_mut(), holder)?.font)),
        WM_SETTEXT | CB_LIMITTEXT => {
            state_of(ctx.dll_mut(), holder)?;
            ctx.fail(WinError::INVALID_COMBOBOX_MESSAGE, CB_ERR)
        }
        WM_GETTEXTLENGTH => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            let chosen = combo.selected.and_then(|index| combo.items.get(crate::guest::host_len(index)));
            let length = u32::try_from(chosen.map_or(0, Vec::len)).map_err(|_| crate::win::state("項目の長さが 32 ビットを超えた"))?;
            Ok(Reply::Return(length))
        }
        WM_SETREDRAW => {
            state_of(ctx.dll_mut(), holder)?;
            if wparam != 0 {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(0))
        }
        CB_ADDSTRING => {
            let text = match text_at(ctx, API, lparam)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            let combo = state_of(ctx.dll_mut(), holder)?;
            let at = count(combo)?;
            combo.items.push(text);
            Ok(Reply::Return(at))
        }
        CB_GETCOUNT => Ok(Reply::Return(count(state_of(ctx.dll_mut(), holder)?)?)),
        CB_GETCURSEL => Ok(Reply::Return(state_of(ctx.dll_mut(), holder)?.selected.unwrap_or(CB_ERR))),
        CB_SETCURSEL if wparam != CB_ERR => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            let (answer, selected) = choose(count(combo)?, combo.selected, wparam);
            combo.selected = selected;
            Ok(Reply::Return(answer))
        }
        CB_RESETCONTENT => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            combo.items.clear();
            combo.selected = None;
            Ok(Reply::Return(1))
        }
        _ if application(message) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// WM_CREATE: 開く一覧の番号を取って自分に知らせ、高さをフォントに合わせる。
///
/// # 契約
/// - 拒む: 測っていない様式なら `End`。ウィンドウの番号が尽きれば `Limit`
/// - 後: 空の状態を覚え、上の列を始めて 1 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を覚えた後で列を始める途中で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, style, .. } = holder;
    if !measured_style(style, MEASURED) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let list = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().derived.insert(hwnd, Derived::Combo(Combo { items: Vec::new(), selected: None, font: 0, list }));
    let height = super::super::needs::font_height(ctx, API, 0)?;
    let mut steps = vec![Step::Succeed, Step::Send(Send::values(hwnd, WM_PARENTNOTIFY, notify(WM_CREATE, LIST_ID), list.0))];
    steps.extend(shift::heighten(ctx, hwnd, height.saturating_add(COMBO_EXTRA_HEIGHT))?);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(1))
}
