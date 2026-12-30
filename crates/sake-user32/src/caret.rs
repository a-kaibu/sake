//! 文字の挿入点 (user32 の `CreateCaret`・`SetCaretPos`・`GetCaretPos`・`HideCaret`・`ShowCaret`・`DestroyCaret`)。
//!
//! 挿入点はメッセージの列 (スレッド) に一つで、作り直すと前のものに替わる。位置はスレッドが覚え、壊しても作り直しても変わらない (Windows 実機
//! guest/caret.golden の destroy.hidden と create の後の位置)。見せる ShowCaret は無いので、画面には何も描かない。

use sake::win::args::{Extent, Hbitmap};

use kome::ThreadId;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use crate::User;
use super::Hwnd;
use sake_user32_core::caret::{Caret, Own, destroy_caret, set_caret_pos};

/// 挿入点の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCaret", portable create_caret),
    row!(User32, "SetCaretPos", pure(guest_caret) set_caret_pos),
    row!(User32, "GetCaretPos", get_caret_pos),
    row!(User32, "HideCaret", portable hide_caret),
    row!(User32, "ShowCaret", portable show_caret),
    row!(User32, "DestroyCaret", pure(guest_caret) destroy_caret),
];

/// `SetCaretPos`・`DestroyCaret` の借りる状態。
fn guest_caret<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Own<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Own { controlled: user.blinks.contains_key(&thread), carets: &mut user.carets, thread }
}

/// 灰色の挿入点を選ぶ hBitmap。
const GRAY: u32 = 1;

/// スレッド `thread` のキャレットをコントロールが持っていなければ、ゲストの挿入点。
///
/// # 契約
/// - 拒む: Edit か RICHEDIT が自分のキャレットを持っていれば `End`
/// - 後: そのスレッドの挿入点の写し (無ければ一度も置いていないもの) @test(sake::guests caret::the_default_host_matches_windows)
pub(super) fn own(user: &User, thread: ThreadId, api: &'static str) -> Result<Caret, End> {
    if user.blinks.contains_key(&thread) {
        return Err(unsupported(api, User32Case::ControlCaret));
    }
    Ok(user.carets.of(thread))
}

/// # 契約
/// - 拒む: NULL でない無いウィンドウ、別のスレッドのウィンドウ、ビットマップでない像、コントロールの持つキャレットなら `End`
/// - 後: 呼んだスレッドの挿入点を、位置を変えずに `hwnd` のものに作り直して TRUE (大きさは像のビットマップの大きさ、像が無いか灰色なら渡した大きさ。最後のエラーは変えない)。NULL なら前の挿入点を残して ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests caret::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hbitmap, Extent, Extent)) -> Result<Reply, End>)]
fn create_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd, bitmap, cx, cy): (Hwnd, Hbitmap, Extent, Extent)) -> Result<Reply, End> {
    const API: &str = "CreateCaret";
    if hwnd.0 == 0 {
        return super::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(FALSE));
    }
    super::paint::own(ctx, API, hwnd.0)?;
    let thread = ctx.thread();
    let size = match bitmap.0 {
        0 | GRAY => (cx.0.cast_unsigned(), cy.0.cast_unsigned()),
        bitmap => super::needs::bitmap_size(ctx, Hgdi(bitmap)).ok_or(unsupported(API, User32Case::CaretWithoutBitmap))?,
    };
    own(ctx.dll(), thread, API)?;
    ctx.dll_mut().carets.create(thread, hwnd, sake_geom::Size { width: size.0, height: size.1 });
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 入力欄の他のコントロールがキャレットを持っているか、置いてからゲストが置き直していないか、kome の失敗なら `End`
/// - 後: 入力欄がキャレットを持てばその左上、他は呼んだスレッドの最後に置いた位置 (挿入点が無くても。置いていなければ (0, 0)) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests caret::the_default_host_matches_windows) @test(sake::guests editline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn get_caret_pos(ctx: &mut Ctx<'_, '_, User>, (out,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GetCaretPos";
    let words = if let Some((x, y)) = crate::control::caret::position(ctx)? {
        [x, y].map(|side| u32::try_from(side).map_err(|_| unsupported(API, User32Case::ControlCaret)))
    } else {
        let at = own(ctx.dll(), ctx.thread(), API)?.at().ok_or(unsupported(API, User32Case::ControlCaret))?;
        [Ok(at.x.cast_unsigned()), Ok(at.y.cast_unsigned())]
    };
    let [x, y] = words;
    match ctx.write_or_raise(out, &sake::guest::le_bytes(&[x?, y?]))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// `HideCaret(hwnd)`。sake は挿入点を画素に描かないので、画面は変わらない。
///
/// # 契約
/// - 拒む: [`held_by`] の拒むもの
/// - 後: [`held_by`] の答え @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn hide_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::control::caret::hide(ctx, hwnd)? {
        return Ok(Reply::Return(TRUE));
    }
    held_by(ctx, "HideCaret", hwnd.0)
}

/// `ShowCaret(hwnd)`。sake は挿入点を画素に描かないので、画面は変わらない。
///
/// # 契約
/// - 拒む: [`held_by`] の拒むもの
/// - 後: [`held_by`] の答え @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn show_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::control::caret::show(ctx, hwnd)? {
        return Ok(Reply::Return(TRUE));
    }
    held_by(ctx, "ShowCaret", hwnd.0)
}

/// 呼んだスレッドの挿入点がウィンドウ `hwnd` のものかの答え。
///
/// # 契約
/// - 拒む: NULL と、無いウィンドウか別のスレッドのウィンドウ、挿入点の無いスレッドなら `End`
/// - 後: `hwnd` のものなら TRUE、他は FALSE。どちらも最後のエラーを変えない @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<Reply, End>)]
fn held_by(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    let held = ctx.dll().carets.held(thread, Hwnd(hwnd)).ok_or(unsupported(api, User32Case::NoCaretToHide))?;
    Ok(Reply::Return(if held { TRUE } else { FALSE }))
}
