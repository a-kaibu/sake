//! 遅れて積むマウスの動き: SetCursorPos・SetCapture・ReleaseCapture の後の WM_MOUSEMOVE。
//!
//! Windows 実機 (guest/dlgspy.golden): SetCursorPos の直ぐ後に SendInput で押すか放したボタンは、動きより先に届き (ok.outside・
//! quit.down)、描き直しの WM_PAINT も動きより先に取り出される (quit.down)。間を空けて押せば動きが先に届く (ok.click)。動きの宛先と
//! MK_* は、届くときの捕まえとボタンで決まる (quit.down の wParam は 1)。そこで、動いたことだけを覚え、刻み一つが過ぎるか、
//! 取り出すものが他に無くなったときに、今の状態で積む。

use kome::{Instant, ThreadId};

use crate::end::End;
use crate::win::env::Env;
use crate::win::state;
use crate::win::user32::User;
use super::{mouse_move, mouse_target, on_screen};

/// 動きを積むまでの時間 (Windows の時計の刻み一つ、ナノ秒)。
const TICK: u64 = 15_625_000;

/// まだ積んでいない動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Moved {
    /// 動いたときの宛先のスレッド。
    thread: ThreadId,
    /// 他の入力より先に積む時刻。
    due: Instant,
}

/// カーソルを (`x`, `y`) へ置く (SetCursorPos)。
///
/// # 契約
/// - 拒む: [`later`] の拒むもの
/// - 後: 画面の内へ収めた位置へカーソルを動かし、位置が変わらなくても動きを覚える ([`later`]、guest/rawmsg.golden の cursor.set.same)。生の入力にはならない (cursor.set) @test(sake::guests rawmsg::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — カーソルを動かした後で [`later`] が止まる
///
/// 篩型で絞らない: 位置はどの値でも (画面の内へ収める)
#[flux_rs::spec(fn(&mut User, &mut Env, i32, i32) -> Result<(), End>)]
pub(in crate::win) fn place(user: &mut User, env: &mut Env<'_>, x: i32, y: i32) -> Result<(), End> {
    user.desktop.cursor = on_screen(user.desktop.screen, x, y);
    later(user, env)
}

/// カーソルの位置だけを変え、動いたかを答える。
///
/// # 契約
/// - 後: 画面の内へ収めた位置をカーソルの位置にし、前と違えば真 @test(sake::guests dlgspy::the_default_host_matches_windows) @test(the_input_scenario_matches_windows)
/// - 変える: user
///
/// 篩型で絞らない: 位置はどの値でも (画面の内へ収める)
#[flux_rs::spec(fn(&mut User, i32, i32) -> bool)]
pub(super) fn put(user: &mut User, x: i32, y: i32) -> bool {
    let pt = on_screen(user.desktop.screen, x, y);
    let moved = pt != user.desktop.cursor;
    user.desktop.cursor = pt;
    moved
}

/// 動いたことを覚える。
///
/// # 契約
/// - 拒む: [`mouse_target`] と [`mouse_move`] の拒むもの
/// - 後: 宛先があれば刻み一つの後の期限で覚え、宛先のスレッドを起こす。無ければその場で離れだけを扱う ([`mouse_move`]) @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 覚えた後でスレッドを起こす途中で止まる
/// - 順序: 覚えてから起こす
pub(in crate::win::user32) fn later(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some((hwnd, _)) = mouse_target(user, user.desktop.cursor, false)? else {
        user.desktop.moved = None;
        return mouse_move(user, env, 0);
    };
    let thread = user.window(hwnd.0).ok_or(state("動きの宛先のウィンドウが無い"))?.thread;
    let due = Instant::from_nanos(env.kernel.now().nanos().saturating_add(TICK));
    user.desktop.moved = Some(Moved { thread, due });
    crate::win::user32::msg::ensure_queue(user, env, thread)?;
    let wake = crate::win::user32::msg::queue(user, thread)?.wake;
    crate::win::user32::msg::signal_from(env, thread, wake)
}

/// 期限の来た動きを積む。
///
/// # 契約
/// - 拒む: [`mouse_move`] の拒むもの
/// - 後: 覚えた動きの期限が今までに来ていれば忘れて積む。他は何もしない @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 忘れた後で積む途中で止まる
pub(in crate::win::user32) fn overdue(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some(Moved { due, .. }) = user.desktop.moved else { return Ok(()) };
    if due > env.kernel.now() {
        return Ok(());
    }
    user.desktop.moved = None;
    mouse_move(user, env, 0)
}

/// 他に取り出すものの無いスレッド `thread` の、覚えた動きを積む。
///
/// # 契約
/// - 拒む: [`mouse_move`] の拒むもの
/// - 後: そのスレッドの動きを覚えていれば、忘れて積んで真。他は何もせず偽 @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 忘れた後で積む途中で止まる
pub(in crate::win::user32) fn idle(user: &mut User, env: &mut Env<'_>, thread: ThreadId) -> Result<bool, End> {
    if user.desktop.moved.is_none_or(|moved| moved.thread != thread) {
        return Ok(false);
    }
    user.desktop.moved = None;
    mouse_move(user, env, 0)?;
    Ok(true)
}

/// スレッド `thread` へ届ける動きを、まだ積まずに覚えているか。
///
/// # 契約
/// - 後: 覚えた動きの宛先のスレッドが `thread` なら真 @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: スレッドはどれでも (比べるだけ)
#[flux_rs::spec(fn(&User, ThreadId) -> bool)]
pub(in crate::win::user32) fn awaited(user: &User, thread: ThreadId) -> bool {
    user.desktop.moved.is_some_and(|moved| moved.thread == thread)
}
