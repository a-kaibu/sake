//! Edit と RICHEDIT のキャレット: フォーカスのあるものの、選択の終わりで点滅する縦の線。ScrollBar はつまみの中の灰色の矩形。
//!
//! Windows 実機 (guest/dlgstart.golden の pixels): 幅 1、行の高さの、色の反転。Edit を描き直すと点き、GetCaretBlinkTime の既定の
//! 530 ミリ秒ごとに反転する。点滅はシステムのタイマーの WM_SYSTIMER で、スレッドが取り出して配ると進む。

use sake_save::Save;
use kome::{Instant, ThreadId};

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake::win::state;
use crate::cases::User32Case;
use crate::{Filter, Hwnd, Message, TickCount, User};

use super::{Kind, look, paint};

/// GetCaretBlinkTime の既定の点滅の間隔 (ミリ秒)。
pub(crate) const BLINK_MILLIS: u32 = 530;
/// 点滅の間隔 (ナノ秒)。
const BLINK: u64 = 530_000_000;
/// WM_SYSTIMER。
const WM_SYSTIMER: u32 = 0x0118;
/// 点滅の WM_SYSTIMER の wParam (タイマーの番号)。
const BLINK_ID: u32 = 0xFFFF;
/// 点滅の WM_SYSTIMER の lParam: 点滅を行う、ゲストから呼べないカーネルの手続きの番地 (実機でも起動ごとに変わる)。
const BLINK_PROC: u32 = 0x8000_0118;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// コントロールの持つ、スレッドの点滅するキャレット。ゲストの挿入点 ([`crate::caret::Caret`]) と同時には無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blink {
    /// 持つ Edit。
    hwnd: Hwnd,
    /// 点いていれば、反転してある矩形 (Edit のクライアントの座標)。
    lit: Option<Area>,
    /// 次に点滅する時刻。
    due: Instant,
    /// HideCaret で隠した回数 (0 でなければ点けない)。
    hidden: u32,
}

/// `now` に点けたか消したキャレットの、次に点滅する時刻。
///
/// # 契約
/// - 後: 530 ミリ秒の後 (あふれは飽和) @kani(user_caret_blinks_later)
pub(crate) const fn after(now: Instant) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(BLINK))
}

/// Edit `edit` がフォーカスを得たので、まだ点いていないキャレットを置く。
///
/// # 契約
/// - 後: 点いていないキャレットを `edit` が持ち、ゲストの挿入点は無い @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn place(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) {
    let (thread, due) = (ctx.at().thread, after(ctx.now()));
    let user = ctx.dll_mut();
    user.carets.yield_to_control(thread);
    user.blinks.insert(thread, Blink { hwnd: edit, lit: None, due, hidden: 0 });
}

/// HideCaret: Edit `edit` が呼んだスレッドのキャレットを持てば、消して隠した回数を増やす (Windows 実機 guest/editline.golden)。
///
/// # 契約
/// - 拒む: 点いたキャレットを消す絵を描けなければ `End`
/// - 後: 持てば反転が無く隠した真、持たなければ偽 @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn hide(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<bool, End> {
    let thread = ctx.at().thread;
    let Some(caret) = held(ctx.dll(), thread, edit) else { return Ok(false) };
    if let Some(area) = caret.lit {
        invert(ctx, edit, area)?;
    }
    ctx.dll_mut().blinks.insert(thread, Blink { lit: None, hidden: caret.hidden.saturating_add(1), ..caret });
    super::super::needs::present(ctx, edit);
    Ok(true)
}

/// ShowCaret: Edit `edit` が隠したキャレットを持てば、隠した回数を減らし、0 になれば点ける。
///
/// # 契約
/// - 拒む: 描けなければ `End`
/// - 後: 隠したキャレットを持てば真、持たないか隠していなければ偽 @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn show(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<bool, End> {
    let thread = ctx.at().thread;
    let Some(caret) = held(ctx.dll(), thread, edit).filter(|caret| caret.hidden > 0) else { return Ok(false) };
    ctx.dll_mut().blinks.insert(thread, Blink { hidden: caret.hidden.saturating_sub(1), ..caret });
    light(ctx, edit)?;
    super::super::needs::present(ctx, edit);
    Ok(true)
}

/// `edit` の持つ、スレッド `thread` のキャレット。
///
/// # 契約
/// - 拒む: キャレットが無いか、他のウィンドウが持てば `None`
/// - 後: キャレットの写し @test(sake::guests dlgstart::the_default_host_matches_windows)
fn held(user: &User, thread: ThreadId, edit: Hwnd) -> Option<Blink> {
    user.blinks.get(&thread).copied().filter(|caret| caret.hwnd == edit)
}

/// スレッドのキャレットを持つ一行の入力欄の、挿入点の左上 (欄のクライアントの座標)。持つ欄が無ければ `None`。
///
/// # 契約
/// - 拒む: [`area`] の拒むもの
/// - 後: 上の値 @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn position(ctx: &mut Ctx<'_, '_, User>) -> Result<Option<(i64, i64)>, End> {
    let Some(edit) = ctx.dll().blinks.get(&ctx.thread()).map(|caret| caret.hwnd) else { return Ok(None) };
    if !matches!(super::paint::control(ctx.dll(), edit)?.1.kind, Kind::Edit { .. } | Kind::ScrollBar { .. }) {
        return Ok(None);
    }
    let area = area(ctx, edit)?;
    Ok(Some((area.left, area.top)))
}

/// Edit `edit` がスレッド `thread` のキャレットを持つか。
///
/// # 契約
/// - 後: 持てば真 @test(sake::guests editline::the_default_host_matches_windows)
pub(super) fn holds(user: &User, thread: ThreadId, edit: Hwnd) -> bool {
    held(user, thread, edit).is_some()
}

/// Edit `edit` がフォーカスを失ったので、キャレットを消して捨てる。
///
/// # 契約
/// - 拒む: 点いたキャレットを消す絵を描けなければ `End`
/// - 後: `edit` のキャレットが無く、反転も戻してある @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn discard(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let thread = ctx.at().thread;
    let Some(caret) = held(ctx.dll(), thread, edit) else { return Ok(()) };
    if let Some(area) = caret.lit {
        invert(ctx, edit, area)?;
    }
    ctx.dll_mut().blinks.remove(&thread);
    Ok(())
}

/// Edit `edit` の背景を塗り直したので、点いたキャレットの反転は残っていない。
///
/// # 契約
/// - 後: `edit` のキャレットは点いていない (ウィンドウが無ければ何もしない) @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn covered(user: &mut User, edit: Hwnd) {
    let Some(thread) = user.window(edit.0).map(|window| window.thread) else { return };
    if let Some(caret) = user.blinks.get_mut(&thread).filter(|caret| caret.hwnd == edit) {
        caret.lit = None;
    }
}

/// 描き直した Edit `edit` が持つキャレットを点け、点滅を初めから数える (持たないか点いていれば何もしない)。
///
/// # 契約
/// - 拒む: Edit の文字の寸法を引けないか描けなければ `End`
/// - 後: 選択の終わりで点き、次の点滅は 530 ミリ秒の後 @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn light(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let thread = ctx.at().thread;
    let Some(caret) = held(ctx.dll(), thread, edit).filter(|caret| caret.lit.is_none() && caret.hidden == 0) else { return Ok(()) };
    let area = area(ctx, edit)?;
    invert(ctx, edit, area)?;
    let due = after(ctx.now());
    ctx.dll_mut().blinks.insert(thread, Blink { lit: Some(area), due, ..caret });
    Ok(())
}

/// スレッド `thread` のキャレットの点滅のうち `filter` が選ぶものの、次の時刻。
///
/// # 契約
/// - 拒む: キャレットが無いか、`filter` がその Edit の WM_SYSTIMER を選ばなければ `None`
/// - 後: 次に点滅する時刻 @test(sake::guests richja::the_default_host_matches_windows)
#[must_use]
pub(crate) fn due(user: &User, thread: ThreadId, filter: Filter) -> Option<Instant> {
    let caret = user.blinks.get(&thread)?;
    filter.accepts(caret.hwnd, WM_SYSTIMER).then_some(caret.due)
}

/// 時刻の来た点滅の WM_SYSTIMER を取り出す。`remove` なら次の時刻へ進める。
///
/// Windows 実機 (guest/richja.golden の blink): hwnd はキャレットを持つ RICHEDIT、wParam は [`BLINK_ID`]、lParam は 0 でない。
/// 点滅は配ったとき ([`blink`]) に起き、取り出しても配らなければ絵は変わらない。
///
/// # 契約
/// - 拒む: `filter` に合う時刻の来た点滅が無ければ `None` で何も変えない
/// - 後: 点滅のメッセージ。`remove` なら次の点滅は `now` の 530 ミリ秒の後 @test(sake::guests richja::the_default_host_matches_windows)
pub(crate) fn take_blink(user: &mut User, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
    let pt = user.desktop.cursor;
    due(user, thread, filter).filter(|due| *due <= now)?;
    let caret = user.blinks.get_mut(&thread)?;
    if remove {
        caret.due = after(now);
    }
    Some(Message { hwnd: caret.hwnd.0, message: WM_SYSTIMER, wparam: u64::from(BLINK_ID), lparam: sake_user32_core::message::signed(BLINK_PROC), time: TickCount::at(now), pt })
}

/// 配られた `message` がキャレットの点滅か ([`take_blink`] の作ったもの)。
///
/// # 契約
/// - 後: 番号・wParam・lParam が [`take_blink`] のものなら真 @kani(user_caret_blink_message)
#[must_use]
pub(crate) const fn blinks(message: u32, wparam: u32, lparam: u32) -> bool {
    message == WM_SYSTIMER && wparam == BLINK_ID && lparam == BLINK_PROC
}

/// 配られた点滅で、`edit` の持つキャレットを反転し、ホストへ見せる。
///
/// # 契約
/// - 拒む: 描けなければ `End`
/// - 後: 見える `edit` なら点いていれば消し、消えていれば点ける。見えないか、キャレットをもう持たなければ何もしない @test(sake::guests dlgstart::the_default_host_matches_windows) @test(sake::guests richja::the_default_host_matches_windows)
pub(crate) fn blink(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let thread = ctx.at().thread;
    let Some(caret) = held(ctx.dll(), thread, edit) else { return Ok(()) };
    let lit = match caret.lit {
        Some(area) => {
            invert(ctx, edit, area)?;
            None
        }
        None if caret.hidden == 0 && crate::family::shown(ctx.dll(), edit) => {
            let area = area(ctx, edit)?;
            invert(ctx, edit, area)?;
            Some(area)
        }
        None => None,
    };
    ctx.dll_mut().blinks.insert(thread, Blink { lit, ..caret });
    super::super::needs::present(ctx, edit);
    Ok(())
}

/// Edit `edit` の選択の終わりのキャレットの矩形。
///
/// # 契約
/// - 拒む: Edit でも RICHEDIT でもないか選択が文字の外なら内部の不変条件の違反、寸法を引けなければ `End`
/// - 後: 余白と、選択の終わりまでの文字の幅の所の、[`look::caret_area`]。RICHEDIT は [`crate::richedit::text::caret_area`] @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn area(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<Area, End> {
    let (window, control) = paint::control(ctx.dll(), edit)?;
    if matches!(control.kind, Kind::ScrollBar { .. }) {
        return Ok(super::scrollbar::caret_area(ctx.dll(), edit));
    }
    if matches!(control.kind, Kind::RichEdit { .. }) {
        return crate::richedit::text::caret_area(ctx, edit);
    }
    let Kind::Edit { selection, .. } = control.kind else { return Err(state("キャレットを持つ Edit でない")) };
    let end = sake::guest::host_len(selection.ends().1);
    let before = window.text.units().get(..end).ok_or(state("Edit の選択の終わりが文字の外"))?;
    let before = sake::win::kernel32::codepage::ansi(before, ctx.core().code_page).ok_or(unsupported(API, User32Case::ControlTextMarks))?;
    let at = super::kind::frame(window.ex_style).origin(paint::margins(ctx, edit)?.0);
    let dc = paint::control_dc(ctx, edit, false)?;
    let size = crate::needs::text_size(ctx, dc, &before)?;
    crate::needs::discard_dc(ctx, dc);
    Ok(look::caret_area(size, look::Along { at, before: size.width }))
}

/// Edit `edit` の矩形 `area` の色を反転する。
///
/// # 契約
/// - 拒む: DC を作れないか描けなければ `End`
/// - 後: 描ける範囲の中の `area` だけが反転した @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn invert(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, area: Area) -> Result<(), End> {
    let dc = paint::control_dc(ctx, edit, false)?;
    let ops = if matches!(paint::control(ctx.dll(), edit)?.1.kind, Kind::ScrollBar { .. }) { super::scrollbar::gray_ops(area) } else { vec![Op::Invert(area)] };
    crate::needs::draw_look(ctx, dc, &ops)?;
    crate::needs::discard_dc(ctx, dc);
    Ok(())
}
