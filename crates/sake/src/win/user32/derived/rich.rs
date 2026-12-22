//! RICHEDIT の手続きを受け継いだウィンドウ (体験版 c02c の TRichEditViewer。guest/richview.golden・guest/richja.ja-golden)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::caption::GWL_EXSTYLE;
use super::super::control::WM_SETFONT;
use super::super::defproc::{WM_SETTEXT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Hwnd, Role};
use super::{Creation, Derived, RICH_EDIT_PROC};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_TABSTOP | ES_READONLY | ES_AUTOVSCROLL | ES_MULTILINE)。
const MEASURED_STYLE: u32 = 0x4421_0844;
/// WS_EX_CLIENTEDGE。
const MEASURED_EX_STYLE: u32 = 0x0000_0200;
/// WS_VSCROLL (作ると外れる)。
const WS_VSCROLL: u32 = 0x0020_0000;
/// GWL_STYLE。
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// 作った RICHEDIT の文字の数の上限。
const DEFAULT_LIMIT: u32 = 0x7FFF;
/// EM_LIMITTEXT (0) の上限。
const LARGEST_LIMIT: u32 = 0x0001_0000;
/// 文字を替えた後の EM_GETMODIFY の答え。
const MODIFIED: u32 = u32::MAX;
/// 背景の色 (COLOR_WINDOW)。
const BACKGROUND: u32 = 0x00FF_FFFF;
/// EM_GETMODIFY。
const EM_GETMODIFY: u32 = 0x00B8;
/// EM_SETMODIFY。
const EM_SETMODIFY: u32 = 0x00B9;
/// EM_LIMITTEXT。
const EM_LIMITTEXT: u32 = 0x00C5;
/// EM_GETLIMITTEXT。
const EM_GETLIMITTEXT: u32 = 0x00D5;
/// EM_EXLIMITTEXT。
const EM_EXLIMITTEXT: u32 = 0x0435;
/// EM_SETBKGNDCOLOR。
const EM_SETBKGNDCOLOR: u32 = 0x0443;
/// EM_STREAMIN。
const EM_STREAMIN: u32 = 0x0449;

/// RICHEDIT の状態。文字そのものはウィンドウの文字が持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RichText {
    /// 文字の数の上限。
    limit: u32,
    /// EM_GETMODIFY の答え。
    modified: u32,
}

/// RICHEDIT の状態だけを読み書きするメッセージの、後の状態と答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージと引数は `None`
/// - 後: EM_GETLIMITTEXT は上限、EM_GETMODIFY は変えた印、EM_SETMODIFY (0) は印を下ろして 0、EM_LIMITTEXT (0) は上限を 0x10000 にして 0、EM_EXLIMITTEXT (0 でない上限) は上限をそれにして 0。始めの背景の色の EM_SETBKGNDCOLOR は同じ色を返す。GWL_STYLE の WM_STYLECHANGED は 1、他の様式のメッセージと WM_SIZE・WM_MOVE・WM_DESTROY・WM_UAHDESTROYWINDOW は 0 @kani(user_rich_state_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べて写すだけ)
#[must_use]
#[flux_rs::spec(fn(RichText, u32, u32, u32) -> Option<(RichText, u32)>)]
pub(super) const fn answer(rich: RichText, message: u32, wparam: u32, lparam: u32) -> Option<(RichText, u32)> {
    match (message, wparam, lparam) {
        (EM_GETLIMITTEXT, 0, 0) => Some((rich, rich.limit)),
        (EM_GETMODIFY, 0, 0) => Some((rich, rich.modified)),
        (EM_SETMODIFY, 0, 0) => Some((RichText { modified: 0, ..rich }, 0)),
        (EM_LIMITTEXT, 0, 0) => Some((RichText { limit: LARGEST_LIMIT, ..rich }, 0)),
        (EM_EXLIMITTEXT, 0, limit) if limit != 0 => Some((RichText { limit, ..rich }, 0)),
        (EM_SETBKGNDCOLOR, 0, BACKGROUND) => Some((rich, BACKGROUND)),
        (WM_STYLECHANGED, GWL_STYLE, _) => Some((rich, 1)),
        (WM_STYLECHANGED, GWL_EXSTYLE, _) | (WM_STYLECHANGING, GWL_STYLE | GWL_EXSTYLE, _) | (WM_SIZE | WM_MOVE | WM_DESTROY | WM_UAHDESTROYWINDOW, _, _) => Some((rich, 0)),
        _ => None,
    }
}

/// WM_NCCREATE: 作り方 `creation` の RICHEDIT の状態を持たせ、棒を外して枠を計り直す。
///
/// # 契約
/// - 拒む: 測った様式でないか、題名が空でなければ `End`。題名を読めなければ access violation
/// - 後: 最後のエラーを 0 にし、今の拡張の様式の WM_STYLECHANGING・WM_STYLECHANGED、WS_VSCROLL を外した枠の変わる SetWindowPos の三つのメッセージ (大きさの決まる前に最後のエラーは ERROR_FILE_NOT_FOUND、後に ERROR_NO_SCROLLBARS)、外した様式の WM_STYLECHANGING・WM_STYLECHANGED を送って 1 @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を持たせた後で列を始める途中で止まる
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Creation) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, creation: Creation) -> Result<Reply, End> {
    let text = match super::super::control::control_text(ctx, RICH_EDIT_PROC, creation.title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if creation.style != MEASURED_STYLE || creation.ex_style != MEASURED_EX_STYLE || !text.is_empty() {
        return Err(unsupported(RICH_EDIT_PROC, User32Case::UnmeasuredDerivedCreation));
    }
    super::adopt(ctx, hwnd, Derived::RichEdit(RichText { limit: DEFAULT_LIMIT, modified: 0 }))?;
    let styles = |index, value| {
        [WM_STYLECHANGING, WM_STYLECHANGED].map(|message| Step::Send(Send { hwnd, message, wparam: Param::Value(index), lparam: Param::Style([value; 2]), check: Check::Nothing }))
    };
    let style = MEASURED_STYLE & !WS_VSCROLL;
    let mut steps = vec![Step::Succeed];
    steps.extend(styles(GWL_EXSTYLE, MEASURED_EX_STYLE));
    let mut frame = super::edges::restyle_steps(ctx, hwnd, style)?;
    let changed = frame.pop().ok_or(state("枠を変える列が空"))?;
    steps.extend(frame);
    steps.extend([Step::Error(WinError::FILE_NOT_FOUND), changed, Step::Error(WinError::NO_SCROLLBARS)]);
    steps.extend(styles(GWL_STYLE, style));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(1))
}

/// ウィンドウ `hwnd` の RICHEDIT の状態を `rich` にする。
///
/// # 契約
/// - 拒む: RICHEDIT の状態の無いウィンドウは内部の不変条件の違反
/// - 後: 状態が `rich` @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, RichText) -> Result<(), End>)]
fn keep(user: &mut User, hwnd: Hwnd, rich: RichText) -> Result<(), End> {
    let Some(Role::Derived(derived)) = user.windows.get_mut(&hwnd).map(|window| &mut window.role) else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    **derived = Derived::RichEdit(rich);
    Ok(())
}

/// 文書を `text` に替え、変えた印を立てる (EM_STREAMIN の終わり)。
///
/// # 契約
/// - 拒む: RICHEDIT の状態の無いウィンドウ (呼び返しの中で壊したウィンドウは Windows で測っていない) と、上限を超える文字なら `End`
/// - 後: ウィンドウの文字が `text`、変えた印が -1 @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの長さでも (上限と比べて写すだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, Vec<u8>) -> Result<(), End>)]
pub(super) fn replace(user: &mut User, hwnd: Hwnd, text: Vec<u8>) -> Result<(), End> {
    let window = user.windows.get_mut(&hwnd).ok_or(unsupported(RICH_EDIT_PROC, User32Case::StreamedWindowGone))?;
    let Role::Derived(derived) = &mut window.role else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    let Derived::RichEdit(rich) = derived.as_mut() else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    if u32::try_from(text.len()).map_or(true, |length| length > rich.limit) {
        return Err(unsupported(RICH_EDIT_PROC, User32Case::RichTextOverLimit));
    }
    rich.modified = MODIFIED;
    window.text = text;
    Ok(())
}

/// 改行が CR LF の組だけか (他の改行を含む文書の WM_GETTEXT は測っていない)。
///
/// # 契約
/// - 後: 一つだけの CR も LF も無ければ真 @test(only_paired_line_ends_are_read_back)
///
/// 篩型で絞らない: 文字はどの長さでも (読むだけ)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn paired_lines(text: &[u8]) -> bool {
    let mut previous = 0;
    for byte in text {
        if (*byte == b'\n') != (previous == b'\r') {
            return false;
        }
        previous = *byte;
    }
    previous != b'\r'
}

/// RICHEDIT `hwnd` のメッセージ (状態は `rich`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、[`super::stream::plain`] でない文字の WM_SETTEXT、改行が CR LF の組でない文書の WM_GETTEXT なら `End`
/// - 後: [`answer`] の状態と答え。WM_SETTEXT は文字を替えて TRUE (最後のエラーは ERROR_ACCESS_DENIED)、WM_SETFONT は 1 (ERROR_INVALID_HANDLE)、WM_CREATE は 0 (ERROR_ACCESS_DENIED)、WM_NCDESTROY は 0 (0)、EM_STREAMIN は [`super::stream::begin`]。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests richja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some((after, value)) = answer(rich, message, wparam, lparam) {
        keep(ctx.dll_mut(), hwnd, after)?;
        return Ok(Reply::Return(value));
    }
    match message {
        WM_CREATE => ctx.fail(WinError::ACCESS_DENIED, 0),
        WM_NCDESTROY => ctx.fail(WinError::SUCCESS, 0),
        WM_SETFONT => ctx.fail(WinError::INVALID_HANDLE, 1),
        WM_SETTEXT => {
            let text = match super::super::control::control_text(ctx, RICH_EDIT_PROC, lparam)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            if !super::stream::plain(ctx.core().code_page, &text) {
                return Err(unsupported(RICH_EDIT_PROC, User32Case::UnmeasuredRichCharacters));
            }
            replace(ctx.dll_mut(), hwnd, text)?;
            ctx.fail(WinError::ACCESS_DENIED, 1)
        }
        EM_STREAMIN => super::stream::begin(ctx, hwnd, wparam, lparam),
        WM_GETTEXT if !ctx.dll().window(hwnd.0).is_some_and(|window| paired_lines(&window.text)) => Err(unsupported(RICH_EDIT_PROC, User32Case::UnmeasuredRichCharacters)),
        WM_NCCALCSIZE | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam)),
        _ => Err(unsupported(RICH_EDIT_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(test)]
mod tests {
    use super::paired_lines;

    /// CR LF の組だけの改行の文書だけを、そのまま読み戻す。
    #[test]
    fn only_paired_line_ends_are_read_back() {
        for text in [b"".as_slice(), b"one", b"one\r\ntwo\r\n", b"\r\n\r\n"] {
            assert!(paired_lines(text), "{text:?}");
        }
        for text in [b"one\ntwo".as_slice(), b"one\r", b"one\rtwo", b"\r\r\n", b"\n"] {
            assert!(!paired_lines(text), "{text:?}");
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{RichText, answer};

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_rich_state_answers() {
        let rich = RichText { limit: kani::any(), modified: kani::any() };
        let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
        let Some((after, value)) = answer(rich, message, wparam, lparam) else { return };
        let limit = match message { 0x00C5 => 0x1_0000, 0x0435 => lparam, _ => rich.limit };
        assert_eq!(after, RichText { limit, modified: if message == 0x00B9 { 0 } else { rich.modified } });
        assert_eq!(value, match message {
            0x00D5 => rich.limit,
            0x00B8 => rich.modified,
            0x0443 => 0x00FF_FFFF,
            0x007D if wparam == 0xFFFF_FFF0 => 1,
            _ => 0,
        });
    }
}
