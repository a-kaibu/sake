//! マウスの捕まえ: SetCapture・ReleaseCapture・GetCapture。
//!
//! SDL 1.2 はボタンを押すと SetCapture し、全て離すと ReleaseCapture する (guest/capture.golden)。
//! 捕まえたウィンドウはポインタがどこにあってもマウスのメッセージを受け、当たりもカーソルも
//! 確かめない ([`crate::win::user32::input::Kind::Mouse`] の `captured`)。ただしボタンを押していなければ、このアプリの
//! どのウィンドウの上でもない所の動きは届かない。捕まえていたウィンドウには、同じウィンドウを捕まえ直しても
//! WM_CAPTURECHANGED (0、新しく捕まえたウィンドウ) を送る。捕まえが替わると、カーソルの位置の WM_MOUSEMOVE を
//! 新しい宛先へ積む (Windows 実機: ReleaseCapture の後でカーソルの下のウィンドウが受ける)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::Hwnd;
use crate::win::env::Env;
use crate::win::user32::seq::{self, Done, Hold, Send, Step};
use crate::end::End;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::Reply;

/// マウスの捕まえの関数。
pub static APIS: [Api; 3] = [
    api!(User32, "SetCapture", set_capture),
    api!(User32, "ReleaseCapture", release_capture),
    api!(User32, "GetCapture", get_capture),
];

/// WM_CAPTURECHANGED。
const WM_CAPTURECHANGED: u32 = 0x0215;

/// 捕まえを `next` に替え、カーソルの位置の WM_MOUSEMOVE を積み、捕まえていたウィンドウがあれば WM_CAPTURECHANGED を
/// 送ってから `value` を返す。
///
/// # 契約
/// - 拒む: 手順を積めなければ `End`
/// - 後: 捕まえを `next` にし、カーソルの位置の WM_MOUSEMOVE を宛先があれば積み ([`crate::win::user32::input::late::later`])、前に捕まえていたウィンドウ (`next` と同じでも) へ WM_CAPTURECHANGED (0、`next`) を送ってから `value` を返す @test(the_capture_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 捕まえを替えた後で積むか手順を積む途中で止まる
/// - 順序: 捕まえを替えてから WM_MOUSEMOVE を積み、WM_CAPTURECHANGED を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Option<Hwnd>, u32) -> Result<Reply, End>)]
fn change(ctx: &mut Ctx<'_, '_, User>, next: Option<Hwnd>, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let previous = std::mem::replace(&mut ctx.dll_mut().desktop.capture, next);
    let (user, _, env) = ctx.parts();
    crate::win::user32::input::late::later(user, env)?;
    match previous {
        Some(lost) => {
            let send = Send::values(lost, WM_CAPTURECHANGED, 0, next.map_or(0, |hwnd| hwnd.0));
            seq::run(ctx, at.thread, vec![Step::Send(send)], Done::Value(value))
        }
        None => Ok(Reply::Return(value)),
    }
}

/// # 契約
/// - 拒む: 無いか別のスレッドのウィンドウ、NULL、kome の失敗なら `End`
/// - 後: マウスをウィンドウに捕まえ、前に捕まえていたウィンドウ (無ければ NULL) を返す。前のウィンドウがあれば (同じウィンドウでも)、それに WM_CAPTURECHANGED を送る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`change`] の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_capture(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    if ctx.dll().window(hwnd).is_none_or(|window| window.thread != at.thread) {
        return Err(unsupported("SetCapture", User32Case::MissingOrForeignOrNullWindow));
    }
    let previous = ctx.dll().desktop.capture.map_or(0, |hwnd| hwnd.0);
    change(ctx, Some(Hwnd(hwnd)), previous)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 捕まえを外して TRUE。捕まえていたウィンドウには WM_CAPTURECHANGED (0、NULL) を送る。捕まえていなければ何もせず TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`change`] の失敗
fn release_capture(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    change(ctx, None, TRUE)
}

/// # 契約
/// - 拒む: なし
/// - 後: 捕まえているウィンドウ (無ければ NULL)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_capture(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().desktop.capture.map_or(0, |hwnd| hwnd.0)))
}

/// ボタンのコントロールがマウスを捕まえる ([`Effect::Capture`](crate::win::user32::seq::Effect))。
///
/// # 契約
/// - 後: 捕まえるウィンドウを `hwnd` にし、コントロールがあれば押し方を覚える @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: user
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd, Hold))]
pub(super) fn hold(user: &mut User, hwnd: Hwnd, hold: Hold) {
    user.desktop.capture = Some(hwnd);
    if let Some(control) = user.control_mut(hwnd) {
        control.hold = Some(hold);
    }
}

/// ボタンのコントロールが捕まえをやめる ([`Effect::Release`](crate::win::user32::seq::Effect))。
///
/// # 契約
/// - 拒む: [`super::late::later`] の拒むもの
/// - 後: コントロールがあれば押し方を忘れ、`hwnd` が捕まえていれば捕まえをやめて動きを覚える @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 捕まえをやめた後で動きを覚える途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, Hwnd) -> Result<(), End>)]
pub(super) fn release(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd) -> Result<(), End> {
    if let Some(control) = user.control_mut(hwnd) {
        control.hold = None;
    }
    if user.desktop.capture == Some(hwnd) {
        user.desktop.capture = None;
        super::late::later(user, env)?;
    }
    Ok(())
}
