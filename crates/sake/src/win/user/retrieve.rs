//! メッセージを取り出す (GetMessageA・PeekMessageA)。
//!
//! 順は、他から送られた処理 (活性化の変化)、投函したメッセージ、WM_QUIT、入力のメッセージ、
//! 描き直しの WM_PAINT、期限を過ぎたタイマ。マウスとホイールの入力は、見るたびにカーソルの下の
//! ウィンドウへ WM_NCHITTEST を送り、取り除くときは続けて WM_SETCURSOR を送る (ホイールは
//! 送らない)。二度押しは取り除くときに判定する (CS_DBLCLKS のクラス、前の押下から 500 ミリ秒
//! 以内、前の位置を中心とする 4×4 の中)。取り除いたキーとボタンのメッセージで同期のキーの状態を
//! 変える (Windows 実機: guest/input.golden)。

use kome::{Deadline, Interruptible, Instant, ThreadId, WaitMode, WaitStart};

use super::input::{Kind, Queued, point_lparam};
use super::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use super::seq::{self, Done};
use super::{Filter, Hwnd, Message, WM_QUIT, WM_TIMER, millis};
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::host::{Button, Vk};
use crate::win::api::{TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Env, Pending, Reply, Windows, access_violation, state};

/// WM_PAINT。
pub const WM_PAINT: u32 = 0x000F;
/// WM_NCHITTEST。
pub const WM_NCHITTEST: u32 = 0x0084;
/// WM_SETCURSOR。
pub const WM_SETCURSOR: u32 = 0x0020;
/// HTCLIENT。
pub const HTCLIENT: u32 = 1;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 0x0008;
/// 二度押しの時間 (GetDoubleClickTime の既定、ミリ秒)。
const DOUBLE_CLICK_TIME: u32 = 500;
/// 二度押しの範囲の半分 (SM_CXDOUBLECLK・SM_CYDOUBLECLK の既定 4 の半分)。
const DOUBLE_CLICK_HALF: i32 = 2;
/// MSG の大きさ。
const MSG_LEN: usize = 28;
/// 一度の GetMessageA の中で、待ちが解けてから取り出し直す回数の上限 (古い知らせを一度捨てる分)。
const RETRIES: u32 = 4;

/// 取り出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// GetMessageA (無ければ待つ)。
    Get,
    /// PeekMessageA。
    Peek {
        /// 取り除くか (PM_REMOVE)。
        remove: bool,
    },
}

/// 入力のメッセージの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 初めから選ぶ。
    Fresh,
    /// WM_NCHITTEST の戻りを待つ。
    Hitting {
        /// 入力の番号。
        serial: u64,
    },
    /// WM_SETCURSOR の戻りを待つ。
    Cursoring {
        /// 入力の番号。
        serial: u64,
    },
}

/// 取り出しの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retrieve {
    /// MSG を書く場所。
    pub msg: Va,
    /// 選び方。
    pub filter: Filter,
    /// 取り出し方。
    pub how: How,
    /// 入力の段。
    pub stage: Stage,
}

impl Retrieve {
    /// 初めから選ぶ取り出し。
    #[must_use]
    pub const fn new(msg: Va, filter: Filter, how: How) -> Retrieve {
        Retrieve { msg, filter, how, stage: Stage::Fresh }
    }

    const fn removes(self) -> bool {
        match self.how {
            How::Get => true,
            How::Peek { remove } => remove,
        }
    }

    const fn at(self, stage: Stage) -> Retrieve {
        Retrieve { stage, ..self }
    }
}

/// MSG の 28 バイト。
fn msg_bytes(message: Message) -> [u8; MSG_LEN] {
    let mut out = [0u8; MSG_LEN];
    let words = [message.hwnd, message.message, message.wparam, message.lparam, message.time, message.pt.x.cast_unsigned(), message.pt.y.cast_unsigned()];
    for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    out
}

/// 取り出したメッセージを書いて返す。書けなければ例外。
fn deliver(win: &Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, message: Message) -> Result<Reply, End> {
    let eip = win.cpu(thread).map_or(0, |cpu| cpu.eip);
    let value = match retrieve.how {
        How::Get => u32::from(message.message != WM_QUIT),
        How::Peek { .. } => TRUE,
    };
    match env.mem(win.process, |mem| mem.write(retrieve.msg, &msg_bytes(message)))? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(eip, fault))),
    }
}

/// 手続きを呼ぶ (取り出しの続きとして)。
fn call(win: &Windows, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Retrieve) -> Result<Reply, End> {
    let window = win.user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    let args = [hwnd.0, message, wparam, lparam].map(Arg::Value).to_vec();
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: Then::Retrieve(then) }))
}

/// 取り出す。
pub fn retrieve_with(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    let fresh = retrieve.at(Stage::Fresh);
    for _ in 0..RETRIES {
        let now = env.kernel.now();
        let queue = super::msg::queue(win, env, thread)?;
        if let Some(step) = queue.incoming.pop_front() {
            return seq::run(win, env, thread, vec![step], Done::Retrieve(fresh));
        }
        if let Some(message) = take_posted(win, thread, fresh, now) {
            return deliver(win, env, thread, fresh, message);
        }
        let queue = win.user.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
        if let Some(entry) = queue.input.iter().find(|entry| fresh.filter.accepts(entry.message.hwnd, entry.message.message)).copied() {
            return input(win, env, thread, fresh, entry);
        }
        if let Some(message) = paint(win, thread, fresh.filter, now) {
            return deliver(win, env, thread, fresh, message);
        }
        if let Some(message) = timer(win, thread, fresh.filter, fresh.removes(), now) {
            return deliver(win, env, thread, fresh, message);
        }
        if let How::Peek { .. } = retrieve.how {
            return Ok(Reply::Return(0));
        }
        let wake = super::msg::queue(win, env, thread)?.wake;
        let deadline = win.user.next_due(thread, fresh.filter).map_or(Deadline::Never, Deadline::At);
        match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Message { msg: fresh.msg, filter: fresh.filter })),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("GetMessageA の待ちが何も無いのに解け続けた"))
}

/// 投函したメッセージか WM_QUIT。
fn take_posted(win: &mut Windows, thread: ThreadId, retrieve: Retrieve, now: Instant) -> Option<Message> {
    let pt = win.user.desktop.cursor;
    let queue = win.user.queues.get_mut(&thread)?;
    if let Some(at) = queue.posted.iter().position(|message| retrieve.filter.accepts(message.hwnd, message.message)) {
        return if retrieve.removes() { queue.posted.remove(at) } else { queue.posted.get(at).copied() };
    }
    let code = queue.quit?;
    if retrieve.removes() {
        queue.quit = None;
    }
    Some(Message { hwnd: 0, message: WM_QUIT, wparam: code, lparam: 0, time: millis(now), pt })
}

/// 描き直しの要る、見えるウィンドウの WM_PAINT (取り除かない。描き直すまで作り続ける)。
fn paint(win: &Windows, thread: ThreadId, filter: Filter, now: Instant) -> Option<Message> {
    let (hwnd, _) = win.user.windows.iter().find(|(hwnd, window)| window.thread == thread && window.visible && window.paint && filter.accepts(hwnd.0, WM_PAINT))?;
    Some(Message { hwnd: hwnd.0, message: WM_PAINT, wparam: 0, lparam: 0, time: millis(now), pt: win.user.desktop.cursor })
}

/// 期限を過ぎたタイマ。取り除くなら次の期限へ進める。
fn timer(win: &mut Windows, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
    let pt = win.user.desktop.cursor;
    let due = win
        .user
        .timers
        .iter_mut()
        .filter(|timer| timer.thread == thread && timer.due <= now && filter.accepts(timer.hwnd, WM_TIMER))
        .min_by_key(|timer| (timer.due, timer.order))?;
    let message = Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: due.proc_addr, time: millis(now), pt };
    if remove {
        due.restart(now);
    }
    Some(message)
}

/// 入力のメッセージ。マウスとホイールは当たりを確かめてから。
fn input(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, entry: Queued) -> Result<Reply, End> {
    match entry.kind {
        Kind::Key { .. } => finish(win, env, thread, retrieve, entry.serial),
        Kind::Mouse { .. } => call(win, Hwnd(entry.message.hwnd), WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
        Kind::Wheel { hit } => call(win, hit, WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
    }
}

/// 取り出しの途中で呼んだ手続きが戻った。
pub fn returned(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, result: u32) -> Result<Reply, End> {
    let serial = match retrieve.stage {
        Stage::Fresh => return Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } | Stage::Cursoring { serial } => serial,
    };
    let found = win.user.queues.get(&thread).and_then(|queue| queue.input.iter().find(|entry| entry.serial == serial)).copied();
    // 手続きの中で入力が取り出された。初めから選び直す。
    let Some(entry) = found else { return retrieve_with(win, env, thread, retrieve.at(Stage::Fresh)) };
    match retrieve.stage {
        Stage::Fresh => Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } => {
            if result != HTCLIENT {
                return Err(unsupported("GetMessageA", "クライアントの外の当たり (WM_NCHITTEST が HTCLIENT 以外)"));
            }
            match (entry.kind, retrieve.removes()) {
                (Kind::Wheel { .. }, true) => finish(win, env, thread, retrieve, serial),
                (Kind::Key { .. } | Kind::Mouse { .. } | Kind::Wheel { .. }, false) => {
                    let message = double_click(win, thread, &entry).unwrap_or(entry.message);
                    deliver(win, env, thread, retrieve, message)
                }
                (Kind::Key { .. } | Kind::Mouse { .. }, true) => {
                    let hwnd = Hwnd(entry.message.hwnd);
                    let lparam = entry.message.message << 16 | result;
                    call(win, hwnd, WM_SETCURSOR, hwnd.0, lparam, retrieve.at(Stage::Cursoring { serial }))
                }
            }
        }
        Stage::Cursoring { serial } => finish(win, env, thread, retrieve, serial),
    }
}

/// 押したボタンが二度押しなら、二度押しのメッセージ。
fn double_click(win: &Windows, thread: ThreadId, entry: &Queued) -> Option<Message> {
    let Kind::Mouse { button: Some((button, true)) } = entry.kind else { return None };
    let window = win.user.window(entry.message.hwnd)?;
    let style = win.user.classes.get(&window.atom).map_or(0, |class| class.style);
    let click = win.user.queues.get(&thread)?.click?;
    let near = |a: i32, b: i32| a.saturating_sub(DOUBLE_CLICK_HALF) <= b && b < a.saturating_add(DOUBLE_CLICK_HALF);
    let quick = entry.message.time.wrapping_sub(click.time) <= DOUBLE_CLICK_TIME;
    let same = click.button == button && click.hwnd.0 == entry.message.hwnd && near(click.pt.x, entry.message.pt.x) && near(click.pt.y, entry.message.pt.y);
    (style & CS_DBLCLKS != 0 && quick && same).then_some(Message { message: entry.message.message.wrapping_add(2), ..entry.message })
}

/// 入力のメッセージを取り除いて返す。同期のキーの状態と二度押しの記録を変える。
fn finish(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, serial: u64) -> Result<Reply, End> {
    let queue = win.user.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let entry = queue.input.iter().find(|entry| entry.serial == serial).copied().ok_or(state("入力のメッセージが無い"))?;
    if !retrieve.removes() {
        return deliver(win, env, thread, retrieve, entry.message);
    }
    let double = double_click(win, thread, &entry);
    let queue = win.user.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))?;
    queue.input.retain(|queued| queued.serial != serial);
    let message = double.unwrap_or(entry.message);
    match entry.kind {
        Kind::Key { side, down, packet } => {
            queue.keys.press_sync(Vk(u8::try_from(entry.message.wparam).unwrap_or(0)), side, down);
            if let Some(unit) = packet {
                queue.packet = unit;
            }
        }
        Kind::Mouse { button: Some((button, down)) } => {
            let vk = match button {
                Button::Left => VK_LBUTTON,
                Button::Right => VK_RBUTTON,
                Button::Middle => VK_MBUTTON,
            };
            queue.keys.press_sync(vk, None, down);
            if down {
                queue.click = match double {
                    Some(_) => None,
                    None => Some(super::input::Click { button, hwnd: Hwnd(entry.message.hwnd), time: entry.message.time, pt: entry.message.pt }),
                };
            }
        }
        Kind::Mouse { button: None } | Kind::Wheel { .. } => {}
    }
    deliver(win, env, thread, retrieve, message)
}
