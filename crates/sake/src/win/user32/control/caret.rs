//! Edit と RICHEDIT のキャレット: フォーカスのあるものの、選択の終わりで点滅する縦の線。
//!
//! Windows 実機 (guest/dlgstart.golden の pixels): 幅 1、行の高さの、色の反転。Edit を描き直すと点き、GetCaretBlinkTime の既定の
//! 530 ミリ秒ごとに反転する。点滅はスレッドがメッセージを取り出すときに進む (Windows ではシステムのタイマー)。

use kome::{Instant, ThreadId};

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::look::Op;
use crate::win::gdi32::surface::Area;
use crate::win::state;
use crate::win::user32::User;
use crate::win::user32::Hwnd;

use super::{Kind, look, repaint};

/// 点滅の間隔 (GetCaretBlinkTime の既定、ナノ秒)。
const BLINK: u64 = 530_000_000;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// スレッドのキャレット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    /// 持つ Edit。
    hwnd: Hwnd,
    /// 点いていれば、反転してある矩形 (Edit のクライアントの座標)。
    lit: Option<Area>,
    /// 次に点滅する時刻。
    due: Instant,
}

/// `now` に点けたか消したキャレットの、次に点滅する時刻。
///
/// # 契約
/// - 後: 530 ミリ秒の後 (あふれは飽和) @kani(user_caret_blinks_later)
pub(in crate::win::user32) const fn after(now: Instant) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(BLINK))
}

/// Edit `edit` がフォーカスを得たので、まだ点いていないキャレットを置く。
///
/// # 契約
/// - 拒む: スレッドのメッセージの列が無ければ内部の不変条件の違反
/// - 後: 点いていないキャレットを `edit` が持つ @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn place(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let (thread, due) = (ctx.at().thread, after(ctx.now()));
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.caret = Some(Caret { hwnd: edit, lit: None, due });
    Ok(())
}

/// Edit `edit` がフォーカスを失ったので、キャレットを消して捨てる。
///
/// # 契約
/// - 拒む: 点いたキャレットを消す絵を描けなければ `End`
/// - 後: `edit` のキャレットが無く、反転も戻してある @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 反転を戻す途中で止まる
pub(super) fn discard(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let thread = ctx.at().thread;
    let Some(caret) = ctx.dll().queues.get(&thread).and_then(|queue| queue.caret).filter(|caret| caret.hwnd == edit) else { return Ok(()) };
    if let Some(area) = caret.lit {
        invert(ctx, edit, area)?;
    }
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.caret = None;
    Ok(())
}

/// Edit `edit` の背景を塗り直したので、点いたキャレットの反転は残っていない。
///
/// # 契約
/// - 拒む: `edit` のスレッドの列が無ければ内部の不変条件の違反
/// - 後: `edit` のキャレットは点いていない (ウィンドウが無ければ何もしない) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: user.queues
/// - 失敗: 何も変えない
pub(super) fn covered(user: &mut User, edit: Hwnd) -> Result<(), End> {
    let Some(thread) = user.window(edit.0).map(|window| window.thread) else { return Ok(()) };
    if let Some(caret) = crate::win::user32::msg::queue(user, thread)?.caret.as_mut().filter(|caret| caret.hwnd == edit) {
        caret.lit = None;
    }
    Ok(())
}

/// 描き直した Edit `edit` が持つキャレットを点け、点滅を初めから数える (持たないか点いていれば何もしない)。
///
/// # 契約
/// - 拒む: Edit の文字の寸法を引けないか描けなければ `End`
/// - 後: 選択の終わりで点き、次の点滅は 530 ミリ秒の後 @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 反転の途中で止まる
pub(super) fn light(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<(), End> {
    let thread = ctx.at().thread;
    let owned = ctx.dll().queues.get(&thread).and_then(|queue| queue.caret).is_some_and(|caret| caret.hwnd == edit && caret.lit.is_none());
    if !owned {
        return Ok(());
    }
    let area = area(ctx, edit)?;
    invert(ctx, edit, area)?;
    let due = after(ctx.now());
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.caret = Some(Caret { hwnd: edit, lit: Some(area), due });
    Ok(())
}

/// スレッド `thread` のキャレットの、次に点滅する時刻。
///
/// # 契約
/// - 拒む: キャレットが無ければ `None`
/// - 後: 次に点滅する時刻 @test(sake::guests dlgstart::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn due(user: &User, thread: ThreadId) -> Option<Instant> {
    user.queues.get(&thread).and_then(|queue| queue.caret).map(|caret| caret.due)
}

/// 時刻の来たキャレットを点滅させ、ホストへ見せる。
///
/// # 契約
/// - 拒む: キャレットが無ければ内部の不変条件の違反、描けなければ `End`
/// - 後: 見える Edit なら点いていれば消し、消えていれば点ける。見えなければ点けない。次の点滅は 530 ミリ秒の後 @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 反転の途中で止まる
pub(in crate::win::user32) fn blink(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let caret = ctx.dll().queues.get(&thread).and_then(|queue| queue.caret).ok_or(state("点滅させるキャレットが無い"))?;
    let edit = caret.hwnd;
    let lit = match caret.lit {
        Some(area) => {
            invert(ctx, edit, area)?;
            None
        }
        None if crate::win::user32::family::shown(ctx.dll(), edit) => {
            let area = area(ctx, edit)?;
            invert(ctx, edit, area)?;
            Some(area)
        }
        None => None,
    };
    let due = after(ctx.now());
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.caret = Some(Caret { hwnd: edit, lit, due });
    let root = ctx.dll().root_of(edit);
    let (user, _, env) = ctx.parts();
    crate::win::user32::paint::present(user, env, root);
    Ok(())
}

/// Edit `edit` の選択の終わりのキャレットの矩形。
///
/// # 契約
/// - 拒む: Edit でも RICHEDIT でもないか選択が文字の外なら内部の不変条件の違反、寸法を引けなければ `End`
/// - 後: 余白と、選択の終わりまでの文字の幅の所の、[`look::caret_area`]。RICHEDIT は [`crate::win::user32::richedit::text::caret_area`] @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn area(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd) -> Result<Area, End> {
    let (window, control) = repaint::control(ctx.dll(), edit)?;
    if matches!(control.kind, Kind::RichEdit { .. }) {
        return crate::win::user32::richedit::text::caret_area(ctx, edit);
    }
    let Kind::Edit { selection, .. } = control.kind else { return Err(state("キャレットを持つ Edit でない")) };
    let end = crate::guest::host_len(selection.ends().1);
    let before = window.text.get(..end).ok_or(state("Edit の選択の終わりが文字の外"))?.to_vec();
    let font = Hgdi(control.font);
    let left = crate::win::user32::needs::edit_margin(ctx, font).map_err(|error| unsupported(API, crate::win::user32::dialog::font_case(error)))?;
    let dc = repaint::canvas(ctx, edit)?;
    let size = crate::win::user32::needs::text_size(ctx, dc, &before)?;
    crate::win::user32::needs::discard_lent(ctx, dc);
    Ok(look::caret_area(size, i64::from(left), size.width))
}

/// Edit `edit` の矩形 `area` の色を反転する。
///
/// # 契約
/// - 拒む: DC を作れないか描けなければ `End`
/// - 後: 描ける範囲の中の `area` だけが反転した @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn invert(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, area: Area) -> Result<(), End> {
    let dc = repaint::canvas(ctx, edit)?;
    crate::win::user32::needs::draw_look(ctx, dc, &[Op::Invert(area)])?;
    crate::win::user32::needs::discard_lent(ctx, dc);
    Ok(())
}
