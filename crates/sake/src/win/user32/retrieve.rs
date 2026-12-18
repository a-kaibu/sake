//! メッセージを取り出す (GetMessageA・PeekMessageA)。
//!
//! 順は、他から送られた処理 (活性化の変化)、投函したメッセージ、WM_QUIT、入力のメッセージ、
//! 描き直しの WM_PAINT、期限を過ぎたタイマ。マウスとホイールの入力は、見るたびにカーソルの下の
//! ウィンドウへ WM_NCHITTEST を送り、取り除くときは続けて WM_SETCURSOR を送る (ホイールは
//! 送らない)。二度押しは取り除くときに判定する (CS_DBLCLKS のクラス、前の押下から 500 ミリ秒
//! 以内、前の位置を中心とする 4×4 の中)。取り除いたキーとボタンのメッセージで同期のキーの状態を
//! 変える (Windows 実機: guest/input.golden)。

use crate::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, Instant, ThreadId, WaitMode, WaitStart};

use super::input::{Kind, Queued, point_lparam};
use super::input::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use super::seq::{self, Done};
use super::{Filter, Hwnd, Message, WM_QUIT, millis};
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
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 初めから選ぶ取り出し @test(the_input_scenario_matches_windows)
    #[must_use]
    pub const fn new(msg: Va, filter: Filter, how: How) -> Retrieve {
        Retrieve { msg, filter, how, stage: Stage::Fresh }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 取り除く取り出し (GetMessage か、PM_REMOVE の PeekMessage) か
    const fn removes(self) -> bool {
        match self.how {
            How::Get => true,
            How::Peek { remove } => remove,
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 段階を `stage` にした取り出し
    const fn at(self, stage: Stage) -> Retrieve {
        Retrieve { stage, ..self }
    }
}

/// 取り出したメッセージを書いて返す。書けなければ例外。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: メッセージを書き、GetMessage は WM_QUIT でないか、PeekMessage は TRUE を返す。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn deliver(win: &Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, message: Message) -> Result<Reply, End> {
    let eip = win.cpu(thread).map_or(0, |cpu| cpu.eip);
    let value = match retrieve.how {
        How::Get => u32::from(message.message != WM_QUIT),
        How::Peek { .. } => TRUE,
    };
    match abi::write_bytes(win.core.process, env, retrieve.msg, &message.to_bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(eip, fault))),
    }
}

/// 手続きを呼ぶ (取り出しの続きとして)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 送り先のウィンドウが無ければ `End`
/// - 後: ウィンドウの手続きを、取り出しの続きとして呼ぶ答え
/// - 失敗: 何も変えない
fn call(win: &Windows, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Retrieve) -> Result<Reply, End> {
    let window = win.user32.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    let args = [hwnd.0, message, wparam, lparam].map(Arg::Value).to_vec();
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: Then::Retrieve(then) }))
}

/// 取り出す。
///
/// # 契約
/// - 前: なし
/// - 拒む: キューを作れない、資源が足りない、待ちが何も無いのに解け続ける、または続きを扱えなければ `End`
/// - 後: 送られた段、投函、入力、描き直し、タイマーの順に一つ取り出す。無ければ PeekMessage は 0、GetMessage は待つ @test(the_input_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — キューを作った後や待ちを始めた後で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 送られた段、投函、入力、WM_PAINT、WM_TIMER の順 (Windows 実機の順) @test(the_input_scenario_matches_windows)
pub fn retrieve_with(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    let fresh = retrieve.at(Stage::Fresh);
    for _ in 0..RETRIES {
        let now = env.kernel.now();
        super::msg::ensure_queue(win, env, thread)?;
        let queue = super::msg::queue(win, thread)?;
        if let Some(step) = queue.incoming.pop_front() {
            return seq::run(win, env, thread, vec![step], Done::Retrieve(fresh));
        }
        if let Some(message) = win.user32.take_posted(thread, fresh.filter, fresh.removes(), now) {
            return deliver(win, env, thread, fresh, message);
        }
        let queue = win.user32.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
        if let Some(entry) = queue.input.iter().find(|entry| fresh.filter.accepts(entry.message.hwnd, entry.message.message)).copied() {
            return input(win, env, thread, fresh, entry);
        }
        if let Some(message) = paint(win, thread, fresh.filter, now) {
            return deliver(win, env, thread, fresh, message);
        }
        if let Some(message) = win.user32.take_timer(thread, fresh.filter, fresh.removes(), now) {
            return deliver(win, env, thread, fresh, message);
        }
        if let How::Peek { .. } = retrieve.how {
            return Ok(Reply::Return(0));
        }
        super::msg::ensure_queue(win, env, thread)?;
        let wake = super::msg::queue(win, thread)?.wake;
        let deadline = win.user32.next_due(thread, fresh.filter).map_or(Deadline::Never, Deadline::At);
        match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Message { msg: fresh.msg, filter: fresh.filter })),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("GetMessageA の待ちが何も無いのに解け続けた"))
}

/// 描き直しの要る、見えるウィンドウの WM_PAINT (取り除かない。描き直すまで作り続ける)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 描き直しの要る見えるウィンドウが無ければ `None`
/// - 後: そのスレッドの描き直しの要る見えるウィンドウの WM_PAINT (取り除かない)
fn paint(win: &Windows, thread: ThreadId, filter: Filter, now: Instant) -> Option<Message> {
    let (hwnd, _) = win.user32.windows.iter().find(|(hwnd, window)| window.thread == thread && window.visible && !window.update.is_empty() && filter.accepts(hwnd.0, WM_PAINT))?;
    Some(Message { hwnd: hwnd.0, message: WM_PAINT, wparam: 0, lparam: 0, time: millis(now), pt: win.user32.desktop.cursor })
}

/// 入力のメッセージ。マウスとホイールは当たりを確かめてから。
///
/// # 契約
/// - 前: `entry` はスレッドの入力の列にある @caller
/// - 拒む: 入力を扱えなければ `End`
/// - 後: キーと WM_MOUSELEAVE と捕まえたマウスはその場で取り出す。他のマウスとホイールは WM_NCHITTEST を送って当たりを確かめる答え
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 取り出す途中で止まる
fn input(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, entry: Queued) -> Result<Reply, End> {
    match entry.kind {
        Kind::Key { .. } | Kind::Leave | Kind::Mouse { captured: true, .. } => finish(win, env, thread, retrieve, entry.serial),
        Kind::Mouse { captured: false, .. } => call(win, Hwnd(entry.message.hwnd), WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
        Kind::Wheel { hit } => call(win, hit, WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
    }
}

/// 取り出しの途中で呼んだ手続きが戻った。
///
/// # 契約
/// - 前: なし
/// - 拒む: 取り出しの途中でない、クライアントの外の当たり、または続きを扱えなければ `End`
/// - 後: 入力が既に無ければ選び直す。当たりを確かめたら、取り除かないなら二度押しを見て返し、取り除くならホイールはそのまま、他は WM_SETCURSOR を送る。カーソルを決めたら取り出す @test(the_input_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 取り出す途中で止まる @test(an_unmappable_host_failure_stops_the_run)
pub fn returned(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, result: u32) -> Result<Reply, End> {
    let serial = match retrieve.stage {
        Stage::Fresh => return Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } | Stage::Cursoring { serial } => serial,
    };
    let found = win.user32.queues.get(&thread).and_then(|queue| queue.input.iter().find(|entry| entry.serial == serial)).copied();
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
                (Kind::Leave, _) => Err(state("当たりを確かめない WM_MOUSELEAVE の当たりの戻り")),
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
///
/// # 契約
/// - 前: なし
/// - 拒む: 押したボタンでない、ウィンドウかキューか前の押しが無い、またはクラスが二度押しを受けないか、時間か位置かボタンかウィンドウが違えば `None`
/// - 後: 二度押しのメッセージ (押しのメッセージの番号 + 2)
fn double_click(win: &Windows, thread: ThreadId, entry: &Queued) -> Option<Message> {
    let Kind::Mouse { button: Some((button, true)), .. } = entry.kind else { return None };
    let window = win.user32.window(entry.message.hwnd)?;
    let style = win.user32.classes.get(&window.atom).map_or(0, |class| class.style);
    let click = win.user32.queues.get(&thread)?.click?;
    let near = |a: i32, b: i32| a.saturating_sub(DOUBLE_CLICK_HALF) <= b && b < a.saturating_add(DOUBLE_CLICK_HALF);
    let quick = entry.message.time.wrapping_sub(click.time) <= DOUBLE_CLICK_TIME;
    let same = click.button == button && click.hwnd.0 == entry.message.hwnd && near(click.pt.x, entry.message.pt.x) && near(click.pt.y, entry.message.pt.y);
    (style & CS_DBLCLKS != 0 && quick && same).then_some(Message { message: entry.message.message.wrapping_add(2), ..entry.message })
}

/// 入力のメッセージを取り除いて返す。同期のキーの状態と二度押しの記録を変える。
///
/// # 契約
/// - 前: なし
/// - 拒む: キューか入力のメッセージが無い、または書けなければ `End`
/// - 後: 取り除くなら入力の列から外し、同期のキーの状態と二度押しの記録を変える。その後でメッセージを書いて返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 列から外した後で書けずに止まる
fn finish(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, retrieve: Retrieve, serial: u64) -> Result<Reply, End> {
    let queue = win.user32.queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let entry = queue.input.iter().find(|entry| entry.serial == serial).copied().ok_or(state("入力のメッセージが無い"))?;
    if !retrieve.removes() {
        return deliver(win, env, thread, retrieve, entry.message);
    }
    let double = double_click(win, thread, &entry);
    let queue = win.user32.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))?;
    queue.input.retain(|queued| queued.serial != serial);
    let message = double.unwrap_or(entry.message);
    match entry.kind {
        Kind::Key { side, down, packet } => {
            queue.keys.press_sync(Vk(u8::try_from(entry.message.wparam).unwrap_or(0)), side, down);
            if let Some(unit) = packet {
                queue.packet = unit;
            }
        }
        Kind::Mouse { button: Some((button, down)), .. } => {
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
        Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave => {}
    }
    deliver(win, env, thread, retrieve, message)
}
