//! メッセージとタイマの関数: 送る (手続きを直に呼ぶ)、投函する、取り出す (待つ)、配る、タイマ。

use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};

use super::api::{WM_CLOSE, WM_NULL, WM_USER, send, window_or_fail};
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

/// `thread` の列。無ければ作る。
pub(crate) fn queue<'w>(win: &'w mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<&'w mut Queue, End> {
    if !win.user.queues.contains_key(&thread) {
        let spec = SignalSpec::new(SignalMode::Consume, 0, 1);
        let wake = or_limit(env.kernel.create_object(win.process, spec))?.map_err(End::Limit)?;
        win.user.queues.insert(thread, Queue::new(wake));
    }
    win.user.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))
}

/// `thread` の列へ積み、待っている GetMessageA へ知らせる。
pub(crate) fn post(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, message: Message) -> Result<(), End> {
    let entry = queue(win, env, thread)?;
    entry.posted.push_back(message);
    let wake = entry.wake;
    env.kernel.signal(wake, SignalOp::Set(1))?;
    Ok(())
}

/// GetMessageA・PeekMessageA の hwnd を選び方にする。無効なウィンドウなら `None`。
fn target(win: &Windows, hwnd: u32) -> Option<Target> {
    match hwnd {
        0 => Some(Target::Any),
        THREAD_ONLY => Some(Target::Thread),
        hwnd => win.user.window(hwnd).map(|_| Target::Window(Hwnd(hwnd))),
    }
}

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

pub(super) fn post_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, message, wparam, lparam]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "PostMessageA";
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(API, "HWND_BROADCAST"));
    }
    let postable = matches!(message, WM_NULL | WM_CLOSE | WM_QUIT) || (WM_USER..0x1_0000).contains(&message);
    if !postable {
        return Err(unsupported(API, "WM_NULL・WM_CLOSE・WM_QUIT 以外の WM_USER より下か 0xFFFF より上のメッセージ"));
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
    let pt = win.user.desktop.cursor;
    post(win, env, owner, Message { hwnd, message, wparam, lparam, time, pt })?;
    Ok(Reply::Return(TRUE))
}

pub(super) fn post_quit_message(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    let entry = queue(win, env, at.thread)?;
    entry.quit = Some(code);
    let wake = entry.wake;
    env.kernel.signal(wake, SignalOp::Set(1))?;
    Ok(Reply::Return(0))
}

pub(super) fn peek_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg, hwnd, first, last, flags]: [u32; 5]) -> Result<Reply, End> {
    if flags & !(PM_REMOVE | PM_NOYIELD) != 0 {
        return Err(unsupported("PeekMessageA", "PM_QS_* の指定"));
    }
    let Some(target) = target(win, hwnd) else { return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, FALSE) };
    let how = How::Peek { remove: flags & PM_REMOVE != 0 };
    retrieve_with(win, env, at.thread, Retrieve::new(Va::new(msg), Filter::new(target, first, last), how))
}

pub(super) fn get_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg, hwnd, first, last]: [u32; 4]) -> Result<Reply, End> {
    let Some(target) = target(win, hwnd) else { return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, u32::MAX) };
    retrieve(win, env, at.thread, Va::new(msg), Filter::new(target, first, last))
}

/// GetMessageA の取り出し (待ちが解けた後も)。
pub(crate) fn retrieve(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, msg: Va, filter: Filter) -> Result<Reply, End> {
    retrieve_with(win, env, thread, Retrieve::new(msg, filter, How::Get))
}

/// ゲストの番地 `msg` の MSG を読む。読めなければ、呼び出しの例外の答え。
pub(super) fn read_msg(win: &Windows, env: &mut Env<'_>, at: At, msg: u32) -> Result<Result<Message, Reply>, End> {
    let mut bytes = [0u8; Message::LEN];
    Ok(match env.mem(win.process, |mem| mem.read(Va::new(msg), &mut bytes))? {
        Ok(()) => Ok(Message::from_bytes(&bytes)),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

pub(super) fn dispatch_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [msg]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "DispatchMessageA";
    let Message { hwnd, message, wparam, lparam, time: _, pt: _ } = match read_msg(win, env, at, msg)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if message == WM_TIMER && lparam != 0 {
        let registered = win.user.timers.iter().any(|timer| timer.thread == at.thread && timer.hwnd == hwnd && timer.id == wparam && timer.proc_addr == lparam);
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
    let id = win.user.set_timer(at.thread, hwnd, id, elapse, proc_addr, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(id))
}

pub(super) fn kill_timer(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, id]: [u32; 2]) -> Result<Reply, End> {
    if hwnd != 0
        && let Err(reply) = window_or_fail(win, env, at, hwnd, FALSE)?
    {
        return Ok(reply);
    }
    // 無いタイマでは FALSE を返し、最後のエラーは変えない (Windows 実機)。
    Ok(Reply::Return(if win.user.kill_timer(at.thread, hwnd, id) { TRUE } else { FALSE }))
}
