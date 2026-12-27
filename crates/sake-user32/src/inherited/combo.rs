//! 選ぶだけの ComboBox (CBS_DROPDOWNLIST) を引き継いだウィンドウの、元の手続き。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり (体験版 b502 の Delphi の TComboBox の使う形):
//! - WM_NCCREATE が様式から WS_VSCROLL を外す。WM_CREATE は開く一覧 (ComboLBox) を作って自分へ WM_PARENTNOTIFY (番号 1000) を送り、自分の高さを
//!   フォントの tmHeight + 8 にして 0 でない値を返す。最後のエラーは 0 になる。
//! - WM_SETFONT は同じ高さの決まりで大きさを変えて 1。
//! - 一覧のメッセージ: CB_ADDSTRING は足した位置、CB_GETCOUNT は数、CB_GETCURSEL は選んだ位置 (無ければ -1)、CB_SETCURSEL は選んだ位置で、
//!   範囲の外なら -1 で選びはそのまま、CB_RESETCONTENT は 1。
//! - 文字を書き込む欄が無いので、WM_SETTEXT と CB_LIMITTEXT は ERROR_INVALID_COMBOBOX_MESSAGE で -1。WM_GETTEXTLENGTH と WM_GETTEXT は選んだ項目の長さと文字 (作ったときの題名は答えない)。
//! - WM_SETREDRAW は 0 を返し、TRUE なら最後のエラーを 0 にする。
//!
//! Common-Controls 6 の manifest のあるプロセス (guest/qlieconf6.golden) では次が違う:
//! - WM_NCCREATE は様式の知らせを、同じ様式、WS_VSCROLL を外した様式の順に送る。開く一覧の知らせは親へも送って TRUE、WM_WINDOWPOSCHANGING は TRUE、高さの変化は SWP_NOCOPYBITS を付ける。
//! - CB_ADDSTRING と選びの替わる CB_SETCURSEL は最後のエラーを 0 にし、WM_SETTEXT と CB_LIMITTEXT は書かず、WM_SETREDRAW は変えない。

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::guest::Va;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use super::super::api::{WM_CREATE, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_SIZE};
use super::super::child::{WM_PARENTNOTIFY, WS_VSCROLL, notify, shift};
use super::super::control::{COMBO_EXTRA_HEIGHT, WM_GETFONT, WM_SETFONT, control_proc};
use super::super::control::combo::{CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_SETCURSEL};
use super::super::defproc::{WM_SETTEXT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::caption::GWL_STYLE;
use super::super::derived::restyle;
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Done, Send, Step};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH, title_count};
use super::super::{Hwnd, Role};
use super::super::Encoding;
use super::{Inherited, Holder, application, holder, measured_style, text_at};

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
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Combo {
    /// 一覧の項目 (足した順)。
    #[save(1)]
    items: Vec<Vec<u8>>,
    /// 選んだ項目の位置。
    #[save(2)]
    selected: Option<u32>,
    /// WM_SETFONT で覚えたフォント (0 は既定のフォント)。
    #[save(3)]
    font: u32,
    /// 開く一覧のウィンドウの番号。
    #[save(4)]
    pub(super) list: Hwnd,
    /// Common-Controls 6 の manifest のあるプロセスの欄か。
    #[save(5, absent = false)]
    themed: bool,
}

/// WM_NCCREATE (Common-Controls 6): 様式の知らせを、同じ様式、WS_VSCROLL を外した様式の順に送って TRUE。
///
/// # 契約
/// - 拒む: 測った様式でなければ `End`
/// - 後: 上の列 @test(sake::guests qlieconf6::the_default_host_matches_windows) @test(sake::guests combotitle::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32) -> Result<Reply, End>)]
fn themed_nccreate(ctx: &mut Ctx<'_, '_, User>, holder: Holder, lparam: u32) -> Result<Reply, End> {
    let [_, _, _, _, _, _, _, _, style, _, _, _] = match ctx.read_or_raise::<[u32; 12]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if !measured_style(style, MEASURED | WS_VSCROLL) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let hwnd = holder.hwnd;
    let mut steps = vec![Step::Succeed];
    steps.extend(restyle(hwnd, GWL_STYLE, [style; 2]));
    steps.extend(restyle(hwnd, GWL_STYLE, [style, style & !WS_VSCROLL]));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄の状態の、Common-Controls 6 の欄かどうか (状態の無いウィンドウは偽)。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests qlieconf6::the_default_host_matches_windows)
#[must_use]
pub(crate) fn themed(user: &User, hwnd: Hwnd) -> bool {
    matches!(user.inherited.get(&hwnd), Some(Inherited::Combo(combo)) if combo.themed)
}

/// CB_SETCURSEL: 項目の数 `count`・今の選び `selected` の一覧で `index` (-1 でない) を選んだ、(答え, 新しい選び)。
///
/// # 契約
/// - 後: 範囲の中なら `index` を選んでそれを答え、範囲の外なら -1 で選びはそのまま @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_combo_choose)
#[must_use]
pub(super) const fn choose(count: u32, selected: Option<u32>, index: u32) -> (u32, Option<u32>) {
    if index < count { (index, Some(index)) } else { (CB_ERR, selected) }
}

/// コンボボックス `holder` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests qlieconf::the_default_host_matches_windows)
fn state_of(user: &mut User, holder: Holder) -> Result<&mut Combo, End> {
    match user.inherited.get_mut(&holder.hwnd) {
        Some(Inherited::Combo(combo)) => Ok(combo),
        Some(Inherited::Tab(_) | Inherited::List(_) | Inherited::Wide) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}

/// WM_GETTEXT: 選んでいる項目の文字 (選んでいなければ空。作ったときの題名は答えない) を `size` - 1 バイトまで写す。
///
/// # 契約
/// - 拒む: [`state_of`] の拒むウィンドウ
/// - 後: `size` が 0 なら何も書かずに 0。他は写したバイトの数で、終わりの 0 も書く。書けなければアクセス違反 @test(sake::guests combotitle::the_default_host_matches_windows)
fn get_text(ctx: &mut Ctx<'_, '_, User>, holder: Holder, size: u32, buffer: u32) -> Result<Reply, End> {
    let combo = state_of(ctx.dll_mut(), holder)?;
    let chosen = combo.selected.and_then(|index| combo.items.get(sake::guest::host_len(index))).cloned().absent(Absent::Unset, Vec::new());
    let length = u32::try_from(chosen.len()).map_err(|_| sake::win::state("項目の長さが 32 ビットを超えた"))?;
    let Some(count) = title_count(Encoding::Ansi, length, size) else {
        return Ok(Reply::Return(0));
    };
    let mut copied: Vec<u8> = chosen.into_iter().take(sake::guest::host_len(count)).collect();
    copied.push(0);
    Ok(Reply::after(ctx.write_or_raise(Va::new(buffer), &copied)?, Reply::Return(count)))
}

/// 一覧の項目の数。
fn count(combo: &Combo) -> Result<u32, End> {
    u32::try_from(combo.items.len()).map_err(|_| sake::win::state("コンボボックスの項目の数が 32 ビットを超えた"))
}

/// ComboBox の手続き (sakeuser32.dll の ComboBoxProc)。ダイアログの ComboBox は [`control_proc`] が受ける。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、CB_SETCURSEL の -1 なら `End`
/// - 後: 作成・枠・位置のメッセージは DefWindowProcA と同じ (WM_NCCREATE は先に WS_VSCROLL を外し、WM_CREATE は [`create`])、他は上の決まりの答え @test(sake::guests qlieconf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn combo_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    if ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Control(_))) {
        return control_proc(ctx, (hwnd, message, wparam, lparam));
    }
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    if holder.visible {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let new_look = themed(ctx.dll(), holder.hwnd);
    match message.0 {
        WM_NCCREATE if super::super::derived::class::common_controls_6(ctx, API)? => themed_nccreate(ctx, holder, lparam.0),
        WM_NCCREATE => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(holder.hwnd) {
                window.style &= !WS_VSCROLL;
            }
            def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        WM_STYLECHANGED => Ok(Reply::Return(u32::MAX)),
        WM_PARENTNOTIFY if new_look => {
            let thread = ctx.thread();
            seq::run(ctx, thread, vec![Step::Send(Send::values(holder.parent, Words { message: WM_PARENTNOTIFY, wparam: wparam.0, lparam: lparam.0 }))], Done::Value(TRUE))
        }
        WM_WINDOWPOSCHANGING if new_look => Ok(Reply::Return(TRUE)),
        WM_NCCALCSIZE | WM_MOVE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_PARENTNOTIFY => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        WM_CREATE => create(ctx, holder),
        WM_SIZE | WM_STYLECHANGING => Ok(Reply::Return(0)),
        WM_SETFONT => {
            state_of(ctx.dll_mut(), holder)?.font = wparam.0;
            let height = super::super::needs::font_height(ctx, API, wparam.0)?;
            let steps = shift::heighten(ctx, holder.hwnd, height.saturating_add(COMBO_EXTRA_HEIGHT))?;
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(1))
        }
        WM_GETFONT => Ok(Reply::Return(state_of(ctx.dll_mut(), holder)?.font)),
        WM_SETTEXT | CB_LIMITTEXT => {
            state_of(ctx.dll_mut(), holder)?;
            if new_look { Ok(Reply::Return(CB_ERR)) } else { ctx.fail(WinError::INVALID_COMBOBOX_MESSAGE, CB_ERR) }
        }
        WM_GETTEXTLENGTH => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            let chosen = combo.selected.and_then(|index| combo.items.get(sake::guest::host_len(index)));
            let length = u32::try_from(chosen.map(Vec::len).absent(Absent::Unset, 0)).map_err(|_| sake::win::state("項目の長さが 32 ビットを超えた"))?;
            Ok(Reply::Return(length))
        }
        WM_GETTEXT => get_text(ctx, holder, wparam.0, lparam.0),
        WM_SETREDRAW => {
            state_of(ctx.dll_mut(), holder)?;
            if wparam.0 != 0 && !new_look {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(0))
        }
        CB_ADDSTRING => {
            let text = match text_at(ctx, API, lparam.0)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            let combo = state_of(ctx.dll_mut(), holder)?;
            let at = count(combo)?;
            combo.items.push(text);
            if new_look {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(at))
        }
        CB_GETCOUNT => Ok(Reply::Return(count(state_of(ctx.dll_mut(), holder)?)?)),
        CB_GETCURSEL => Ok(Reply::Return(state_of(ctx.dll_mut(), holder)?.selected.absent(Absent::Unset, CB_ERR))),
        CB_SETCURSEL if wparam.0 != CB_ERR => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            let (answer, selected) = choose(count(combo)?, combo.selected, wparam.0);
            let changed = combo.selected != selected;
            combo.selected = selected;
            if new_look && changed {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(answer))
        }
        CB_RESETCONTENT => {
            let combo = state_of(ctx.dll_mut(), holder)?;
            combo.items.clear();
            combo.selected = None;
            Ok(Reply::Return(1))
        }
        _ if application(message.0) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// WM_CREATE: 開く一覧の番号を取って自分に知らせ、高さをフォントに合わせる。
///
/// # 契約
/// - 拒む: 測っていない様式なら `End`。ウィンドウの番号が尽きれば `Limit`
/// - 後: 空の状態を覚え、上の列を始めて 1 @test(sake::guests qlieconf::the_default_host_matches_windows)
fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, style, .. } = holder;
    if !measured_style(style, MEASURED) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let list = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    let themed = super::super::derived::class::common_controls_6(ctx, API)?;
    ctx.dll_mut().inherited.insert(hwnd, Inherited::Combo(Combo { items: Vec::new(), selected: None, font: 0, list, themed }));
    let height = super::super::needs::font_height(ctx, API, 0)?;
    let mut steps = vec![Step::Succeed, Step::Send(Send::values(hwnd, Words { message: WM_PARENTNOTIFY, wparam: notify(WM_CREATE, LIST_ID), lparam: list.0 }))];
    steps.extend(shift::heighten(ctx, hwnd, height.saturating_add(COMBO_EXTRA_HEIGHT))?);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(1))
}
