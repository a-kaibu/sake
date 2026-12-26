//! RICHEDIT (riched32。guest/richview.golden・guest/rtfja.ja-golden) と RichEdit20A (riched20 だけを読み込む体験版 c02c の
//! TRichEditViewer。guest/rich20.golden・guest/rich20ja.ja-golden) の手続きを受け継いだウィンドウ。
//!
//! 二つの版の違い (どちらも Windows 実機):
//! - 要らない縦の棒を外すのは、RICHEDIT は WM_NCCREATE の中、RichEdit20A は WM_CREATE の中。
//! - WM_SETTEXT の後の EM_GETMODIFY は、RICHEDIT は -1、RichEdit20A は 0。
//! - RTF でない SF_RTF の後の EM_GETMODIFY は、RICHEDIT は -1、RichEdit20A は前のまま。
//! - 一つだけの CR と LF を WM_GETTEXTLENGTH は、RICHEDIT は 1 バイト、RichEdit20A は CR LF の 2 バイトに数える。

use core::num::TryFromIntError;
use sake_save::Save;
use sake::end::End;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::caption::GWL_EXSTYLE;
use super::super::control::{WM_GETDLGCODE, WM_SETFONT};
use super::super::defproc::{WM_ERASEBKGND, WM_NCPAINT, WM_SETTEXT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::input::{WM_KEYUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::retrieve::{WM_NCHITTEST, WM_PAINT};
use super::super::seq::{self, Check, Done, Param, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Hwnd, Role};
use super::{Base, Creation, Derived, WM_UPDATEUISTATE};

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
pub(super) const EM_GETMODIFY: u32 = 0x00B8;
/// EM_SETMODIFY。
pub(super) const EM_SETMODIFY: u32 = 0x00B9;
/// EM_LIMITTEXT。
pub(super) const EM_LIMITTEXT: u32 = 0x00C5;
/// EM_GETLIMITTEXT。
const EM_GETLIMITTEXT: u32 = 0x00D5;
/// EM_EXLIMITTEXT。
const EM_EXLIMITTEXT: u32 = 0x0435;
/// EM_SETBKGNDCOLOR。
const EM_SETBKGNDCOLOR: u32 = 0x0443;
/// EM_STREAMIN。
const EM_STREAMIN: u32 = 0x0449;

/// EM_GETEVENTMASK。
const EM_GETEVENTMASK: u32 = 0x043B;
/// EM_SETEVENTMASK。
const EM_SETEVENTMASK: u32 = 0x0445;
/// EM_AUTOURLDETECT。
const EM_AUTOURLDETECT: u32 = 0x045B;
/// ENM_LINK。
const ENM_LINK: u32 = 0x0400_0000;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL を立てる WM_UPDATEUISTATE の wParam。
const HIDE_CUES: u32 = 0x0003_0001;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL を下ろす WM_UPDATEUISTATE の wParam。
const SHOW_CUES: u32 = 0x0003_0002;
/// EM_GETLINECOUNT。
const EM_GETLINECOUNT: u32 = 0x00BA;
/// EM_LINEINDEX。
const EM_LINEINDEX: u32 = 0x00BB;
/// DLGC_WANTARROWS | DLGC_WANTTAB | DLGC_WANTALLKEYS | DLGC_HASSETSEL | DLGC_WANTCHARS。
const DIALOG_CODE: u32 = 0x008F;
/// VK_RETURN。
const VK_RETURN: u32 = 0x0D;

/// RichEdit の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edition {
    /// RICHEDIT (riched32 の 1.0)。
    #[save(1)]
    One,
    /// RichEdit20A (riched20)。
    #[save(2)]
    Two,
}

/// RichEdit の状態。文字そのものはウィンドウの文字が持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct RichText {
    /// 版。
    #[save(1)]
    edition: Edition,
    /// 文字の数の上限。
    #[save(2)]
    limit: u32,
    /// EM_GETMODIFY の答え。
    #[save(3)]
    modified: u32,
    /// 親へ知らせる出来事 (EM_SETEVENTMASK)。
    #[save(4)]
    events: u32,
    /// 並べる書体 (WM_SETFONT)。
    #[save(5)]
    font: u32,
    /// リンクを見つけるか (EM_AUTOURLDETECT)。
    #[save(6)]
    links: bool,
    /// 読んだ文書。
    #[save(7)]
    seen: Seen,
}

/// 今までに読んだ文書 (SF_TEXT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Seen {
    /// 日本語の文書をまだ読んでいない。
    #[save(1)]
    Plain,
    /// 最後に読んだものが初めての日本語の文書。
    #[save(2)]
    First,
    /// 日本語の文書を読んだ後で、また読んだ (どの行も日本語の高さになる)。
    #[save(3)]
    Later,
}

impl Seen {
    /// 日本語の文字が `japanese` の通りにある文書を読んだ後。
    ///
    /// # 契約
    /// - 後: 日本語の文書を一度読めば [`Seen::First`]、その後は [`Seen::Later`] のまま @kani(user_rich_seen)
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> Seen)]
    const fn after(self, japanese: bool) -> Seen {
        match (self, japanese) {
            (Seen::Plain, false) => Seen::Plain,
            (Seen::Plain, true) => Seen::First,
            (Seen::First | Seen::Later, _) => Seen::Later,
        }
    }
}

impl RichText {
    /// 作ったばかりの状態。
    ///
    /// # 契約
    /// - 後: 上限 0x7FFF、変えた印も知らせる出来事も無い @test(sake::guests rich20::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Edition) -> RichText)]
    const fn new(edition: Edition) -> RichText {
        RichText { edition, limit: DEFAULT_LIMIT, modified: 0, events: 0, font: 0, links: false, seen: Seen::Plain }
    }

    /// 版。
    ///
    /// # 契約
    /// - 後: 作ったときの版 @test(sake::guests rich20::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Edition)]
    pub(super) const fn edition(&self) -> Edition {
        self.edition
    }

    /// 並べる書体。
    ///
    /// # 契約
    /// - 後: 最後の WM_SETFONT の書体 @test(sake::wizard wizlines_matches_japanese_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn font(&self) -> u32 {
        self.font
    }

    /// 並べる書体を `font` にする。
    ///
    /// # 契約
    /// - 後: 書体が `font` @test(sake::wizard wizlines_matches_japanese_windows)
    /// - 変える: self.font
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(super) const fn dress(&mut self, font: u32) {
        self.font = font;
    }

    /// リンクを見つけるか。
    ///
    /// # 契約
    /// - 後: EM_AUTOURLDETECT (1) を受けていれば真 @test(sake::wizard wizlines_matches_japanese_windows)
    #[must_use]
    pub(super) const fn finds_links(&self) -> bool {
        self.links
    }

    /// 今の文書の前にも、日本語の文書を読んだか。
    ///
    /// # 契約
    /// - 後: 上の答え @kani(user_rich_seen)
    #[must_use]
    pub(super) const fn kept(&self) -> bool {
        matches!(self.seen, Seen::Later)
    }
}

/// 文書の替え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// WM_SETTEXT。
    Set,
    /// SF_TEXT の EM_STREAMIN。
    Read {
        /// ASCII でない文字があるか。
        japanese: bool,
    },
    /// RTF でない文書の SF_RTF の EM_STREAMIN。
    Refused,
}

/// 文書を `change` で替えた後の変えた印 (`before` は前の印)。
///
/// # 契約
/// - 拒む: RichEdit20A で、印のある文書の WM_SETTEXT (Windows で測っていない) なら `None`
/// - 後: 読んだ文書は -1、RICHEDIT は他も -1、RichEdit20A は WM_SETTEXT も断られた RTF も前のまま @kani(user_rich_modified) @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests rich20::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (写すだけ)
#[must_use]
#[flux_rs::spec(fn(Edition, Change, u32) -> Option<u32>)]
pub(super) const fn modified_after(edition: Edition, change: Change, before: u32) -> Option<u32> {
    match (edition, change) {
        (Edition::One, _) | (Edition::Two, Change::Read { .. }) => Some(MODIFIED),
        (Edition::Two, Change::Set) if before != 0 => None,
        (Edition::Two, Change::Set | Change::Refused) => Some(before),
    }
}

/// RICHEDIT の状態だけを読み書きするメッセージの、後の状態と答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージと引数は `None`
/// - 後: どちらの版も、EM_GETLIMITTEXT は上限、EM_GETMODIFY は変えた印、EM_SETMODIFY (0) は印を下ろして 0、EM_LIMITTEXT (0) は上限を 0x10000 にして 0、EM_EXLIMITTEXT (0 でない上限) は上限をそれにして 0。始めの背景の色の EM_SETBKGNDCOLOR は同じ色を返す。GWL_STYLE の WM_STYLECHANGED は 1、他の様式のメッセージと WM_SIZE・WM_MOVE・WM_UAHDESTROYWINDOW は 0。RichEdit20A は、EM_GETEVENTMASK が知らせる出来事、始めの EM_SETEVENTMASK (ENM_LINK) が前の 0、EM_AUTOURLDETECT (1) と点線と下線を両方隠すか現す WM_UPDATEUISTATE と Enter の WM_KEYUP が 0、WM_GETDLGCODE が 0x8F @kani(user_rich_state_answers)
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
        (WM_STYLECHANGED, GWL_EXSTYLE, _) | (WM_STYLECHANGING, GWL_STYLE | GWL_EXSTYLE, _) | (WM_SIZE | WM_MOVE | WM_UAHDESTROYWINDOW, _, _) => Some((rich, 0)),
        _ => match rich.edition {
            Edition::One => None,
            Edition::Two => answer_two(rich, message, wparam, lparam),
        },
    }
}

/// [`answer`] の、RichEdit20A だけで測ったメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージと引数は `None`
/// - 後: [`answer`] の RichEdit20A の答え @kani(user_rich_state_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べて写すだけ)
#[must_use]
#[flux_rs::spec(fn(RichText, u32, u32, u32) -> Option<(RichText, u32)>)]
const fn answer_two(rich: RichText, message: u32, wparam: u32, lparam: u32) -> Option<(RichText, u32)> {
    match (message, wparam, lparam) {
        (EM_GETEVENTMASK, 0, 0) => Some((rich, rich.events)),
        (EM_SETEVENTMASK, 0, ENM_LINK) if rich.events == 0 => Some((RichText { events: ENM_LINK, ..rich }, 0)),
        (EM_AUTOURLDETECT, 1, 0) => Some((RichText { links: true, ..rich }, 0)),
        (WM_GETDLGCODE, 0, 0) => Some((rich, DIALOG_CODE)),
        (WM_UPDATEUISTATE, HIDE_CUES | SHOW_CUES, 0) | (WM_KEYUP, VK_RETURN, _) => Some((rich, 0)),
        _ => None,
    }
}

/// `value` へ替える様式の知らせ (WM_STYLECHANGING・WM_STYLECHANGED) の段。様式はもう替わっていて、前も後も `value`。
///
/// # 契約
/// - 後: 二つの段 @test(sake::guests richview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (段に写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, u32) -> [Step; 2])]
pub(super) fn styles(hwnd: Hwnd, index: u32, value: u32) -> [Step; 2] {
    [WM_STYLECHANGING, WM_STYLECHANGED].map(|message| Step::Send(Send { hwnd, message, wparam: Param::Value(index), lparam: Param::Style([value; 2]), check: Check::Nothing }))
}

/// WM_NCCREATE: 作り方 `creation` の、版 `edition` の RichEdit の状態を持たせる。RICHEDIT は棒も外して枠を計り直す。
///
/// # 契約
/// - 拒む: 測った様式でないか、題名が空でなければ `End`。題名を読めなければ access violation
/// - 後: 最後のエラーを 0 にし、今の拡張の様式の WM_STYLECHANGING・WM_STYLECHANGED を送って 1。RICHEDIT はその後に [`unbar`] の段を送り、RichEdit20A は版 6 のクラスを使い始めたと覚える @test(sake::guests ctltwo::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests rich20::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を持たせた後で列を始める途中で止まる
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Edition, Creation) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, edition: Edition, creation: Creation) -> Result<Reply, End> {
    let api = Base::RichEdit(edition).proc_name();
    let text = match super::super::control::messages::control_text(ctx, api, creation.title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if creation.style != MEASURED_STYLE || creation.ex_style != MEASURED_EX_STYLE || !text.is_empty() {
        return Err(unsupported(api, User32Case::UnmeasuredDerivedCreation));
    }
    super::adopt(ctx, hwnd, Derived::RichEdit(RichText::new(edition)))?;
    let mut steps = vec![Step::Succeed];
    steps.extend(styles(hwnd, GWL_EXSTYLE, MEASURED_EX_STYLE));
    match edition {
        Edition::One => steps.extend(unbar(ctx, hwnd, Some(WinError::FILE_NOT_FOUND))?),
        Edition::Two => {
            let queries = &mut ctx.dll_mut().local.class_queries;
            *queries = queries.begin();
        }
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(1))
}

/// 要らない縦の棒を外す段: WS_VSCROLL を外した枠の変わる SetWindowPos の三つのメッセージと、外した様式の WM_STYLECHANGING・
/// WM_STYLECHANGED。大きさの決まった後 (`measured` があれば) と、三つの後で、最後のエラーが替わる。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 上の段。三つの後の最後のエラーは ERROR_NO_SCROLLBARS @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests rich20::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 枠の大きさを決める途中で止まる
///
/// 篩型で絞らない: エラーの番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Option<WinError>) -> Result<Vec<Step>, End>)]
fn unbar(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, measured: Option<WinError>) -> Result<Vec<Step>, End> {
    let style = MEASURED_STYLE & !WS_VSCROLL;
    let mut steps = super::edges::restyle_steps(ctx, hwnd, style)?;
    let changed = steps.pop().ok_or(state("枠を変える列が空"))?;
    steps.extend(measured.map(Step::Error));
    steps.extend([changed, Step::Error(WinError::NO_SCROLLBARS)]);
    steps.extend(styles(hwnd, GWL_STYLE, style));
    Ok(steps)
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
    let window = user.windows.get_mut(hwnd).ok_or(state("RICHEDIT のウィンドウが無い"))?;
    let Role::Derived(derived) = &mut window.role else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    **derived = Derived::RichEdit(rich);
    Ok(())
}

/// 文書を `text` に `change` で替える。
///
/// # 契約
/// - 拒む: RICHEDIT の状態の無いウィンドウ (呼び返しの中で壊したウィンドウは Windows で測っていない) と、上限を超える文字と、[`modified_after`] の拒む替え方なら `End`
/// - 後: ウィンドウの文字が `text`、変えた印が [`modified_after`]、読んだ文書が [`Seen::after`] で、その状態を返す @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの長さでも (上限と比べて写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Change, &[u8]) -> Result<RichText, End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, change: Change, text: &[u8]) -> Result<RichText, End> {
    const API: &str = "EM_STREAMIN";
    let title = super::super::wintext::title(ctx, text)?;
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported(API, User32Case::StreamedWindowGone))?;
    let Role::Derived(derived) = &mut window.role else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    let Derived::RichEdit(rich) = derived.as_mut() else {
        return Err(state("RICHEDIT の状態が無い"));
    };
    let over = match u32::try_from(text.len()) {
        Ok(length) => length > rich.limit,
        Err(TryFromIntError { .. }) => true,
    };
    if over {
        return Err(unsupported(API, User32Case::RichTextOverLimit));
    }
    rich.modified = modified_after(rich.edition, change, rich.modified).ok_or(unsupported(API, User32Case::UnmeasuredDerivedMessage))?;
    if let Change::Read { japanese } = change {
        rich.seen = rich.seen.after(japanese);
    }
    let after = *rich;
    window.text = title;
    Ok(after)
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

/// 一つだけの CR と LF を CR LF に数えた `text` の長さ (RichEdit20A の WM_GETTEXTLENGTH。guest/rich20.golden の second.text)。
///
/// # 契約
/// - 拒む: CR CR LF のある文書 (Windows で測っていない) は `None`
/// - 後: 長さに、一つだけの CR と LF の数を足す @test(only_paired_line_ends_are_read_back)
///
/// 篩型で絞らない: 文字はどの長さでも (数えるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> Option<usize>)]
fn length_with_pairs(text: &[u8]) -> Option<usize> {
    if text.windows(3).any(|three| three == b"\r\r\n") {
        return None;
    }
    let ends = text.iter().filter(|byte| matches!(byte, b'\r' | b'\n')).count();
    let paired = text.windows(2).filter(|two| *two == b"\r\n").count().checked_mul(2)?;
    text.len().checked_add(ends.checked_sub(paired)?)
}

/// RichEdit `hwnd` のメッセージ (状態は `rich`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージ、[`super::stream::plain`] でない文字の WM_SETTEXT、改行が CR LF の組でない文書の WM_GETTEXT (RichEdit20A は CR CR LF のある文書の WM_GETTEXTLENGTH も) なら `End`
/// - 後: [`answer`] の状態と答え。WM_SETTEXT は文字を替えて TRUE (最後のエラーは ERROR_ACCESS_DENIED)、WM_SETFONT は 1 (ERROR_INVALID_HANDLE)、WM_CREATE は 0 (ERROR_ACCESS_DENIED。RichEdit20A はその後で [`unbar`] の段を送る)、EM_STREAMIN は [`super::stream::begin`]。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests richview::the_default_host_matches_windows) @test(sake::wizard rtfja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    let api = Base::RichEdit(rich.edition).proc_name();
    if let Some((after, value)) = answer(rich, message, wparam, lparam) {
        keep(ctx.dll_mut(), hwnd, after)?;
        return Ok(Reply::Return(value));
    }
    match message {
        WM_CREATE => {
            ctx.set_last_error(WinError::ACCESS_DENIED)?;
            match rich.edition {
                Edition::One => Ok(Reply::Return(0)),
                Edition::Two => {
                    let steps = unbar(ctx, hwnd, None)?;
                    let thread = ctx.thread();
                    seq::run(ctx, thread, steps, Done::Value(0))
                }
            }
        }
        WM_NCCALCSIZE => {
            if wparam == 0 && rich.edition == Edition::Two {
                ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
            }
            def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))
        }
        // 最後のエラーを 0 にするのは、RichEdit20A は WM_DESTROY (guest/rich20.golden の destroy.first)、RICHEDIT は WM_NCDESTROY。
        WM_DESTROY if rich.edition == Edition::One => Ok(Reply::Return(0)),
        WM_DESTROY | WM_NCDESTROY => ctx.fail(WinError::SUCCESS, 0),
        WM_SETFONT => {
            super::remember_font(ctx, hwnd, wparam)?;
            ctx.fail(WinError::INVALID_HANDLE, 1)
        }
        WM_NCPAINT | WM_ERASEBKGND | WM_PAINT | WM_SETFOCUS | WM_KILLFOCUS | WM_IME_SETCONTEXT | WM_NCHITTEST | EM_GETLINECOUNT | EM_LINEINDEX if rich.edition == Edition::Two => {
            seen(ctx, hwnd, rich, [message, wparam, lparam])
        }
        WM_SETTEXT => {
            let text = match super::super::control::messages::control_text(ctx, api, lparam)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            if !super::stream::plain(ctx.core().code_page, &text) {
                return Err(unsupported(api, User32Case::UnmeasuredRichCharacters));
            }
            replace(ctx, hwnd, Change::Set, &text)?;
            ctx.fail(WinError::ACCESS_DENIED, 1)
        }
        EM_STREAMIN => super::stream::begin(ctx, hwnd, wparam, lparam),
        WM_GETTEXT | WM_GETTEXTLENGTH => {
            let text = &ctx.dll().window(hwnd.0).ok_or(state("RichEdit のウィンドウが無い"))?.text;
            let text = super::super::wintext::ansi(ctx, api, text)?;
            if paired_lines(&text) {
                return def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)));
            }
            let length = match rich.edition {
                Edition::One => Some(text.len()),
                Edition::Two => length_with_pairs(&text),
            };
            let length = length.filter(|_| message == WM_GETTEXTLENGTH).and_then(|length| u32::try_from(length).ok());
            length.map(Reply::Return).ok_or(unsupported(api, User32Case::UnmeasuredRichCharacters))
        }
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(unsupported(api, User32Case::UnmeasuredDerivedMessage)),
    }
}

/// 見える欄 (RichEdit20A) の描画とフォーカスと行のメッセージ。
///
/// # 契約
/// - 拒む: 隠れた欄の描画のメッセージと、[`super::view`] の拒むものなら `End`
/// - 後: 描画とフォーカスと行は [`super::view`] の通りで、WM_ERASEBKGND は何もせず TRUE。WM_IME_SETCONTEXT と WM_NCHITTEST は DefWindowProcA と同じ @test(sake::wizard wizrich_matches_japanese_windows) @test(sake::wizard wizlines_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, RichText, [u32; 3]) -> Result<Reply, End>)]
fn seen(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rich: RichText, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    match message {
        EM_GETLINECOUNT => super::view::lines(ctx, hwnd, rich, None),
        EM_LINEINDEX => super::view::lines(ctx, hwnd, rich, Some(wparam)),
        WM_IME_SETCONTEXT | WM_NCHITTEST => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ if !super::super::family::shown(ctx.dll(), hwnd) => Err(unsupported(super::RICH_EDIT_20_PROC, User32Case::UnmeasuredDerivedMessage)),
        WM_NCPAINT => super::view::frame(ctx, hwnd),
        WM_ERASEBKGND => Ok(Reply::Return(sake::win::api::TRUE)),
        WM_PAINT => super::view::paint(ctx, hwnd),
        _ => super::view::focus(ctx, hwnd, message == WM_SETFOCUS),
    }
}

#[cfg(test)]
mod tests {
    use super::{length_with_pairs, paired_lines};

    /// CR LF の組だけの改行の文書だけを、そのまま読み戻す。
    #[test]
    fn only_paired_line_ends_are_read_back() {
        for text in [b"".as_slice(), b"one", b"one\r\ntwo\r\n", b"\r\n\r\n"] {
            assert!(paired_lines(text), "{text:?}");
        }
        for text in [b"one\ntwo".as_slice(), b"one\r", b"one\rtwo", b"\r\r\n", b"\n"] {
            assert!(!paired_lines(text), "{text:?}");
        }
        assert_eq!(length_with_pairs(b"one\ntwo\rthree"), Some(15));
        assert_eq!(length_with_pairs(b"one\r\ntwo\r"), Some(10));
        assert_eq!(length_with_pairs(b"one\r\r\n"), None);
    }
}

#[cfg(kani)]
mod proofs;
