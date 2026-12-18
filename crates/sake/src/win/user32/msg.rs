//! メッセージとタイマの関数: 送る (手続きを直に呼ぶ)、投函する、取り出す (待つ)、配る、タイマ。

use crate::win::abi::{self, Guest};
use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};

use super::api::{WM_CLOSE, WM_NULL, WM_USER, send, window_or_fail};
use super::input::{WM_KEYDOWN, WM_KEYUP};
use super::retrieve::{How, Retrieve, retrieve_with};
use super::{Filter, Hwnd, Message, Queue, Target, WM_QUIT, WM_TIMER, millis};
use crate::end::{End, or_limit};

use crate::guest::Va;
use crate::win::api::{At, FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation, state};

/// HWND_BROADCAST。
const HWND_BROADCAST: u32 = 0xFFFF;
/// GetMessageA・PeekMessageA の hwnd の -1 (スレッドへのメッセージだけ)。
const THREAD_ONLY: u32 = 0xFFFF_FFFF;
/// PM_REMOVE・PM_NOYIELD。
const PM_REMOVE: u32 = 0x0001;
const PM_NOYIELD: u32 = 0x0002;

/// `thread` の列を、無ければ作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 起こす合図を作れなければ `End` で何も変えない
/// - 後: `thread` のメッセージの列がある (無ければ起こす合図とともに作る)
/// - 変える: env, win
/// - 失敗: 変えうる env — 借りるだけで、kome の `create_object` は失敗では何も作らない (kome の契約)
pub(crate) fn ensure_queue(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    if !win.user32.queues.contains_key(&thread) {
        let spec = SignalSpec::new(SignalMode::Consume, 1);
        let wake = or_limit(env.kernel.create_object(win.core.process, spec))?.map_err(End::Limit)?;
        win.user32.queues.insert(thread, Queue::new(wake));
    }
    Ok(())
}

/// `thread` の列を貸す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 列が無ければ `End` (先に [`ensure_queue`] で作る)
/// - 後: `thread` のメッセージの列を貸す
/// - 変える: win
/// - 失敗: 何も変えない
pub(crate) fn queue(win: &mut Windows, thread: ThreadId) -> Result<&mut Queue, End> {
    win.user32.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))
}

/// `thread` の列へ積み、待っている GetMessageA へ知らせる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 列を作れない、または合図を送れなければ `End`
/// - 後: `thread` の列の投函へ積み、待っている GetMessageA へ合図を送る
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 積んだ後で合図を送れずに止まる
/// - 順序: 積んでから合図を送る
pub(crate) fn post(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, message: Message) -> Result<(), End> {
    ensure_queue(win, env, thread)?;
    let entry = queue(win, thread)?;
    entry.posted.push_back(message);
    let wake = entry.wake;
    env.kernel.signal(win.core.process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// GetMessageA・PeekMessageA の hwnd を選び方にする。無効なウィンドウなら `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無効なウィンドウなら `None`
/// - 後: GetMessageA・PeekMessageA の hwnd の選び方 (0 は全て、-1 はスレッドだけ、他はそのウィンドウ)
fn target(win: &Windows, hwnd: u32) -> Option<Target> {
    match hwnd {
        0 => Some(Target::Any),
        THREAD_ONLY => Some(Target::Thread),
        hwnd => win.user32.window(hwnd).map(|_| Target::Window(Hwnd(hwnd))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: HWND_BROADCAST、または別のスレッドのウィンドウなら `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn send_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, message, wparam, lparam]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SendMessageA";
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(API, "HWND_BROADCAST"));
    }
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported(API, "別のスレッドのウィンドウへの送信"));
    }
    send(win, Hwnd(hwnd), message, Arg::Value(wparam), Arg::Value(lparam), Then::Result)
}

/// # 契約
/// - 前: なし
/// - 拒む: 別のスレッドのウィンドウなら `End`
/// - 後: WM_SETTEXT (0、文字列) を送り、手続きの結果を返す (既定の処理は題名を替えて TRUE)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn set_window_text_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, text]: [u32; 2]) -> Result<Reply, End> {
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported("SetWindowTextA", "別のスレッドのウィンドウ"));
    }
    send(win, Hwnd(hwnd), super::defproc::WM_SETTEXT, Arg::Value(0), Arg::Value(text), Then::Result)
}

/// # 契約
/// - 前: なし
/// - 拒む: HWND_BROADCAST、または投函できないメッセージなら `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。そうでなければ持ち主のスレッド (0 なら呼んだスレッド) の列へ積んで TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 積んだ後で合図を送れずに止まる
pub(super) fn post_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, message, wparam, lparam]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "PostMessageA";
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(API, "HWND_BROADCAST"));
    }
    // 投函されたキーは機器入力と違い、キーの状態を変えず、繰り返しをまとめない。
    let postable = matches!(message, WM_NULL | WM_CLOSE | WM_QUIT | WM_KEYDOWN | WM_KEYUP) || (WM_USER..0x1_0000).contains(&message);
    if !postable {
        return Err(unsupported(API, "WM_NULL・WM_CLOSE・WM_QUIT・WM_KEYDOWN・WM_KEYUP 以外の WM_USER より下か 0xFFFF より上のメッセージ"));
    }
    let owner = if hwnd == 0 {
        at.thread
    } else {
        match window_or_fail(win, env, at, hwnd, FALSE)? {
            Ok(window) => window.thread,
            Err(reply) => return Ok(reply),
        }
    };
    let time = millis(env.kernel.now());
    let pt = win.user32.desktop.cursor;
    post(win, env, owner, Message { hwnd, message, wparam, lparam, time, pt })?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 列を作れない、または合図を送れなければ `End`
/// - 後: 呼んだスレッドの列に WM_QUIT の印 (`code`) を立て、合図を送って 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 印を立てた後で合図を送れずに止まる
pub(super) fn post_quit_message(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    ensure_queue(win, env, at.thread)?;
    let entry = queue(win, at.thread)?;
    entry.quit = Some(code);
    let wake = entry.wake;
    env.kernel.signal(win.core.process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(0))
}

/// # 契約
/// - 前: なし
/// - 拒む: PM_QS_* の指定、または取り出せなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。そうでなければ (PM_REMOVE なら取り除いて) 取り出し、無ければ 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 取り出す途中で止まる
pub(super) fn peek_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg, hwnd, first, last, flags]: [u32; 5]) -> Result<Reply, End> {
    if flags & !(PM_REMOVE | PM_NOYIELD) != 0 {
        return Err(unsupported("PeekMessageA", "PM_QS_* の指定"));
    }
    let Some(target) = target(win, hwnd) else { return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, FALSE) };
    let how = How::Peek { remove: flags & PM_REMOVE != 0 };
    retrieve_with(win, env, at.thread, Retrieve::new(Va::new(msg), Filter::new(target, first, last), how))
}

/// # 契約
/// - 前: なし
/// - 拒む: 取り出せなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で -1。そうでなければ取り出す (無ければ待つ)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 取り出す途中で止まる
pub(super) fn get_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg, hwnd, first, last]: [u32; 4]) -> Result<Reply, End> {
    let Some(target) = target(win, hwnd) else { return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, u32::MAX) };
    retrieve(win, env, at.thread, Va::new(msg), Filter::new(target, first, last))
}

/// GetMessageA の取り出し (待ちが解けた後も)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 取り出せなければ `End`
/// - 後: GetMessageA の取り出し (待ちが解けた後も)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 取り出す途中で止まる
pub(crate) fn retrieve(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, msg: Va, filter: Filter) -> Result<Reply, End> {
    retrieve_with(win, env, thread, Retrieve::new(msg, filter, How::Get))
}

/// ゲストの番地 `msg` の MSG を読む。読めなければ、呼び出しの例外の答え。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: ゲストの番地 `msg` の MSG。読めなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_msg(win: &Windows, env: &mut Env<'_>, at: At, msg: u32) -> Result<Result<Message, Reply>, End> {
    let mut bytes = [0u8; Message::LEN];
    Ok(match abi::read_into(win.core.process, env, Va::new(msg), &mut bytes).or_fault()? {
        Ok(()) => Ok(Message::from_bytes(&bytes)),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// # 契約
/// - 前: なし
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、または別のスレッドのウィンドウなら `End`
/// - 後: TIMERPROC のある WM_TIMER はそれを呼ぶ。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す。MSG を読めなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn dispatch_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "DispatchMessageA";
    let Message { hwnd, message, wparam, lparam, time: _, pt: _ } = match read_msg(win, env, at, msg)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if message == WM_TIMER && lparam != 0 {
        let registered = win.user32.timers.iter().any(|timer| timer.thread == at.thread && timer.hwnd == hwnd && timer.id == wparam && timer.proc_addr == lparam);
        if !registered {
            return Err(unsupported(API, "登録していない TIMERPROC の WM_TIMER"));
        }
        let now = millis(env.kernel.now());
        let args = [hwnd, WM_TIMER, wparam, now].map(Arg::Value).to_vec();
        // 手続きの EAX をそのまま返す (TIMERPROC は値を返さない型だが、Windows 実機はそうする)。
        return Ok(Reply::Call(Callback { target: lparam, args, then: Then::Result }));
    }
    if hwnd == 0 {
        return Ok(Reply::Return(0));
    }
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported(API, "別のスレッドのウィンドウへのメッセージ"));
    }
    send(win, Hwnd(hwnd), message, Arg::Value(wparam), Arg::Value(lparam), Then::Result)
}

/// # 契約
/// - 前: なし
/// - 拒む: 別のスレッドのウィンドウ、ウィンドウのタイマの番号 0、またはタイマを覚えられなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければタイマを置いて (同じ番号は置き直して) その番号
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn set_timer(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, id, elapse, proc_addr]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SetTimer";
    if hwnd != 0 {
        let window = match window_or_fail(win, env, at, hwnd, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        if window.thread != at.thread {
            return Err(unsupported(API, "別のスレッドのウィンドウのタイマ"));
        }
        if id == 0 {
            return Err(unsupported(API, "ウィンドウのタイマの番号 0"));
        }
    }
    let now = env.kernel.now();
    let id = win.user32.set_timer(at.thread, hwnd, id, elapse, proc_addr, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(id))
}

/// # 契約
/// - 前: なし
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。タイマがあれば消して TRUE、無ければ最後のエラーを変えずに FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn kill_timer(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, id]: [u32; 2]) -> Result<Reply, End> {
    if hwnd != 0
        && let Err(reply) = window_or_fail(win, env, at, hwnd, FALSE)?
    {
        return Ok(reply);
    }
    // 無いタイマでは FALSE を返し、最後のエラーは変えない (Windows 実機)。
    Ok(Reply::Return(if win.user32.kill_timer(at.thread, hwnd, id) { TRUE } else { FALSE }))
}
