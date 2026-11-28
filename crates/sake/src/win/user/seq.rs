//! 順に送るメッセージの列: 活性化・フォーカス・表示の変化が手続きへ送るメッセージを、一つずつ
//! 送っては戻りを待ち、最後に関数の結果を返す。
//!
//! 列の段 ([`Step`]) には、メッセージを送る段のほかに、その時点の状態で中身が決まる段
//! (フォーカスを移す、外す) と、状態を変える段 ([`Effect`]) がある。同じスレッドの関数
//! (ShowWindow など) は列をその場で処理し、他から来た変化 (ホストのフォーカス、別のスレッドの
//! 活性化) は相手のスレッドの [`super::Queue::incoming`] に積まれ、そのスレッドがメッセージを
//! 取り出すときに処理される。
//!
//! Windows 実機の順 (guest/input.golden): 活性化は WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE の
//! 後にフォーカスを移し (DefWindowProcA の WM_ACTIVATE が移す。手続きが移さなければ、戻った後に
//! 移す)、フォーカスを移すと WM_IME_SETCONTEXT・WM_SETFOCUS を、外すと WM_KILLFOCUS・
//! WM_IME_SETCONTEXT を送る。

use std::collections::VecDeque;

use kome::ThreadId;

use super::retrieve::Retrieve;
use super::{Hwnd, input};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::gdi::Hgdi;
use crate::win::gdi::surface::{Area, Region};
use crate::win::{Env, Reply, Windows, state};

/// WM_SETFOCUS。
pub const WM_SETFOCUS: u32 = 0x0007;
/// WM_KILLFOCUS。
pub const WM_KILLFOCUS: u32 = 0x0008;
/// WM_IME_SETCONTEXT。
pub const WM_IME_SETCONTEXT: u32 = 0x0281;
/// WM_IME_SETCONTEXT の lParam (ISC_SHOWUIALL)。
pub const ISC_SHOWUIALL: u32 = 0xC000_000F;

/// WINDOWPOS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPos {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// Z 順で前に置くウィンドウ (0 なら HWND_TOP)。
    pub after: u32,
    /// 位置と大きさ。
    pub rect: [i32; 4],
    /// SWP_* の組。
    pub flags: u32,
}

impl WindowPos {
    /// 28 バイトの形。
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let [x, y, cx, cy] = self.rect.map(i32::cast_unsigned);
        [self.hwnd.0, self.after, x, y, cx, cy, self.flags].iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// 引数の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    /// 値。
    Value(u32),
    /// WINDOWPOS (引数はスタックに置いた中身のアドレス)。手続きが中身を変えたら扱わない。
    Pos(WindowPos),
    /// 送る間だけのウィンドウの DC (描ける範囲は更新の領域、無ければクライアントの全体)。
    Dc,
}

/// 結果の確かめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// 結果を使わない。
    Nothing,
    /// WM_ERASEBKGND の結果: 消去の求めを済ませ、0 なら「背景を消していない」を立てる
    /// (次の BeginPaint の fErase。Windows 実機 guest/gui.golden)。
    Erase(Hwnd),
    /// 0 なら扱わない (変化を拒む結果)。
    ZeroUnsupported(&'static str),
}

/// 送るメッセージ一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send {
    /// 宛先。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// 引数。
    pub wparam: Param,
    /// 引数。
    pub lparam: Param,
    /// 結果の確かめ方。
    pub check: Check,
}

impl Send {
    /// 値の引数で、結果を使わない。
    #[must_use]
    pub const fn values(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Send {
        Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing }
    }
}

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 見えるようにし、Z 順の先頭に置き、描き直しを要るにする。
    Show(Hwnd),
    /// 隠し、Z 順から外す。
    Hide(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置く。
    Activate(Hwnd),
    /// 活性のウィンドウを無くす (他のアプリへ移った)。
    Deactivate,
    /// ウィンドウの並びが変わった: カーソルの下のウィンドウへ WM_MOUSEMOVE を作る。
    Arranged,
    /// 更新の領域を空にする (描き直しを済ませた)。
    Validate(Hwnd),
}

/// 列の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// メッセージを送る。
    Send(Send),
    /// そのスレッドのフォーカスを `Hwnd` へ移す (既にあれば何もしない)。
    Focus(Hwnd),
    /// `Hwnd` が活性のままで、そのスレッドにフォーカスが無ければ、フォーカスを移す
    /// (WM_ACTIVATE の手続きが移さなかった場合)。
    FocusIfNone(Hwnd),
    /// そのスレッドのフォーカスを外す。
    Unfocus,
    /// 状態を変える。
    Effect(Effect),
}

/// 送り終えたときの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    /// この値を関数の結果にする。
    Value(u32),
    /// メッセージを取り出し直す。
    Retrieve(Retrieve),
    /// 隠し終えたウィンドウの破棄を続ける (WM_DESTROY を送る)。
    Destroy {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 破棄の結果。
        done: u32,
    },
    /// BeginPaint を終える (PAINTSTRUCT を書いて DC を返す)。
    BeginPaint(super::paint::Painting),
}

/// 送ったメッセージの、戻りで確かめること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sent {
    check: Check,
    pos: Option<WindowPos>,
    dc: Option<Hgdi>,
}

/// 送っている途中の列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    steps: VecDeque<Step>,
    done: Done,
    sent: Option<Sent>,
}

const API: &str = "メッセージの列";

/// 列を始める。
pub fn run(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, steps: Vec<Step>, done: Done) -> Result<Reply, End> {
    win.user.sequences.entry(thread).or_default().push(Sequence { steps: steps.into(), done, sent: None });
    next(win, env, thread)
}

/// 送ったメッセージの手続きが戻った。
pub fn returned(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let sequence = win.user.sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    let sent = sequence.sent.take().ok_or(state("送ったメッセージの記録が無い"))?;
    if let Some(dc) = sent.dc {
        win.gdi.remove(dc);
    }
    match sent.check {
        Check::Nothing => {}
        Check::ZeroUnsupported(case) => {
            if result == 0 {
                return Err(unsupported(API, case));
            }
        }
        Check::Erase(hwnd) => {
            if let Some(window) = win.user.windows.get_mut(&hwnd) {
                window.erase = false;
                window.unerased = result == 0;
            }
        }
    }
    if let Some(pos) = sent.pos
        && contents.first().is_none_or(|bytes| *bytes != pos.bytes())
    {
        return Err(unsupported(API, "手続きが書き換えた WINDOWPOS"));
    }
    next(win, env, thread)
}

/// 次の段を処理する。送る段で止まり、尽きたら続きへ進む。
fn next(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    loop {
        let sequence = win.user.sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        let Some(step) = sequence.steps.pop_front() else {
            let done = sequence.done;
            win.user.sequences.get_mut(&thread).and_then(Vec::pop);
            return finish(win, env, thread, done);
        };
        let expanded = match step {
            Step::Send(send) => {
                if let Some(reply) = send_now(win, thread, send)? {
                    return Ok(reply);
                }
                Vec::new()
            }
            Step::Focus(hwnd) => focus(win, env, thread, hwnd)?,
            Step::FocusIfNone(hwnd) => {
                let active = win.user.desktop.active == Some(hwnd);
                let none = win.user.queues.get(&thread).is_none_or(|queue| queue.focus.is_none());
                if active && none { focus(win, env, thread, hwnd)? } else { Vec::new() }
            }
            Step::Unfocus => unfocus(win, thread),
            Step::Effect(effect) => {
                input::apply(win, env, effect)?;
                Vec::new()
            }
        };
        let sequence = win.user.sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
        for step in expanded.into_iter().rev() {
            sequence.steps.push_front(step);
        }
    }
}

/// ウィンドウのクライアントの全体 (クライアントの座標)。
pub(super) fn window_bounds(win: &Windows, hwnd: Hwnd) -> Result<Area, End> {
    let (width, height) = win.user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client.size();
    Ok(Area::at(0, 0, i64::from(width), i64::from(height)))
}

/// メッセージを送る。宛先が既に無ければ送らない (`None`)。
fn send_now(win: &mut Windows, thread: ThreadId, send: Send) -> Result<Option<Reply>, End> {
    let Some(window) = win.user.window(send.hwnd.0) else { return Ok(None) };
    let target = window.proc_addr;
    let mut dc = None;
    let mut pos = None;
    let mut arg = |param: Param, win: &mut Windows| -> Result<Arg, End> {
        Ok(match param {
            Param::Value(value) => Arg::Value(value),
            Param::Pos(value) => {
                pos = Some(value);
                Arg::Block(value.bytes())
            }
            Param::Dc => {
                let update = win.user.window(send.hwnd.0).map(|window| window.update.clone()).unwrap_or_default();
                let system = if update.is_empty() { Region::rect(window_bounds(win, send.hwnd)?) } else { update };
                let handle = win.gdi.window_dc(send.hwnd, system).ok_or(End::Limit(kome::Resource::Objects))?;
                dc = Some(handle);
                Arg::Value(handle.0)
            }
        })
    };
    let wparam = arg(send.wparam, win)?;
    let lparam = arg(send.lparam, win)?;
    let sequence = win.user.sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    sequence.sent = Some(Sent { check: send.check, pos, dc });
    let args = vec![Arg::Value(send.hwnd.0), Arg::Value(send.message), wparam, lparam];
    Ok(Some(Reply::Call(Callback { target, args, then: Then::Sequence })))
}

/// フォーカスを `hwnd` へ移す段。
fn focus(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let queue = super::msg::queue(win, env, thread)?;
    match queue.focus {
        Some(current) if current == hwnd => Ok(Vec::new()),
        Some(_) => Err(unsupported(API, "別のウィンドウからのフォーカスの移動")),
        None => {
            queue.focus = Some(hwnd);
            Ok(vec![Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL)), Step::Send(Send::values(hwnd, WM_SETFOCUS, 0, 0))])
        }
    }
}

/// フォーカスを外す段 (新しいフォーカスはこのスレッドに無い)。
fn unfocus(win: &mut Windows, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = win.user.queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    vec![Step::Send(Send::values(hwnd, WM_KILLFOCUS, 0, 0)), Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL))]
}

/// 列を送り終えた。
fn finish(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, done: Done) -> Result<Reply, End> {
    match done {
        Done::Value(value) => Ok(Reply::Return(value)),
        Done::Retrieve(retrieve) => super::retrieve::retrieve_with(win, env, thread, retrieve),
        Done::Destroy { hwnd, done } => super::api::destroy_hidden(win, hwnd, done),
        Done::BeginPaint(painting) => super::paint::begin_paint_done(win, env, painting),
    }
}
