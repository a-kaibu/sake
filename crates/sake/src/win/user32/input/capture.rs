//! マウスの捕まえ: SetCapture・ReleaseCapture・GetCapture。
//!
//! SDL 1.2 はボタンを押すと SetCapture し、全て離すと ReleaseCapture する (guest/capture.golden)。
//! 捕まえたウィンドウはポインタがどこにあってもマウスのメッセージを受け、当たりもカーソルも
//! 確かめない ([`crate::win::user32::input::Kind::Mouse`] の `captured`)。ただしボタンを押していなければ、このアプリの
//! どのウィンドウの上でもない所の動きは届かない。捕まえていたウィンドウには、同じウィンドウを捕まえ直しても
//! WM_CAPTURECHANGED (0、新しく捕まえたウィンドウ) を送る。捕まえが替わると、カーソルの位置の WM_MOUSEMOVE を
//! 新しい宛先へ積む (Windows 実機: ReleaseCapture の後でカーソルの下のウィンドウが受ける)。

use crate::win::user32::Hwnd;
use crate::win::user32::seq::{self, Done, Send, Step};
use crate::end::End;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows};

/// マウスの捕まえの関数。
pub static APIS: [Api; 3] = [
    api!("user32", "SetCapture", set_capture),
    api!("user32", "ReleaseCapture", release_capture),
    api!("user32", "GetCapture", get_capture),
];

/// WM_CAPTURECHANGED。
const WM_CAPTURECHANGED: u32 = 0x0215;

/// 捕まえを `next` に替え、カーソルの位置の WM_MOUSEMOVE を積み、捕まえていたウィンドウがあれば WM_CAPTURECHANGED を
/// 送ってから `value` を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 手順を積めなければ `End`
/// - 後: 捕まえを `next` にし、カーソルの位置の WM_MOUSEMOVE を宛先があれば積み ([`crate::win::user32::input::mouse_move`])、前に捕まえていたウィンドウ (`next` と同じでも) へ WM_CAPTURECHANGED (0、`next`) を送ってから `value` を返す @test(the_capture_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 捕まえを替えた後で積むか手順を積む途中で止まる
/// - 順序: 捕まえを替えてから WM_MOUSEMOVE を積み、WM_CAPTURECHANGED を送る
fn change(win: &mut Windows, env: &mut Env<'_>, at: At, next: Option<Hwnd>, value: u32) -> Result<Reply, End> {
    let previous = std::mem::replace(&mut win.user32.desktop.capture, next);
    crate::win::user32::input::mouse_move(win, env)?;
    match previous {
        Some(lost) => {
            let send = Send::values(lost, WM_CAPTURECHANGED, 0, next.map_or(0, |hwnd| hwnd.0));
            seq::run(win, env, at.thread, vec![Step::Send(send)], Done::Value(value))
        }
        None => Ok(Reply::Return(value)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 無いか別のスレッドのウィンドウ、NULL、kome の失敗なら `End`
/// - 後: マウスをウィンドウに捕まえ、前に捕まえていたウィンドウ (無ければ NULL) を返す。前のウィンドウがあれば (同じウィンドウでも)、それに WM_CAPTURECHANGED を送る
/// - 変える: env, win
/// - 失敗: 変えうる env, win — [`change`] の失敗
fn set_capture(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    if win.user32.window(hwnd).is_none_or(|window| window.thread != at.thread) {
        return Err(unsupported("SetCapture", "無いか別のスレッドのウィンドウか NULL"));
    }
    let previous = win.user32.desktop.capture.map_or(0, |hwnd| hwnd.0);
    change(win, env, at, Some(Hwnd(hwnd)), previous)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 捕まえを外して TRUE。捕まえていたウィンドウには WM_CAPTURECHANGED (0、NULL) を送る。捕まえていなければ何もせず TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — [`change`] の失敗
fn release_capture(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    change(win, env, at, None, TRUE)
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 捕まえているウィンドウ (無ければ NULL)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_capture(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.user32.desktop.capture.map_or(0, |hwnd| hwnd.0)))
}
