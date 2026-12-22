//! メッセージを取り出す (GetMessageA・PeekMessageA)。
//!
//! 順は、他から送られた処理 (活性化の変化)、投函したメッセージ、WM_QUIT、入力のメッセージ、
//! 描き直しの WM_PAINT、期限を過ぎたタイマ。マウスとホイールの入力は、見るたびにカーソルの下の
//! ウィンドウへ WM_NCHITTEST を送り、取り除くときは続けて WM_SETCURSOR を送る (ホイールは
//! 送らない)。二度押しは取り除くときに判定する (CS_DBLCLKS のクラス、前の押下から 500 ミリ秒
//! 以内、前の位置を中心とする 4×4 の中)。取り除いたキーとボタンのメッセージで同期のキーの状態を
//! 変える (Windows 実機: guest/input.golden)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, Instant, ThreadId, WaitMode, WaitStart};

use super::hit::{Fate, Hit};
use super::input::{Kind, Queued, point_lparam};
use super::input::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use super::seq::{self, Check, Done, Param, Send, Step};
use super::{Filter, Hwnd, Message, TickCount, WM_QUIT};
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::host::{Button, Vk};
use crate::win::api::{TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Pending, Reply, access_violation, state};

/// WM_PAINT。
pub const WM_PAINT: u32 = 0x000F;
/// WM_NCHITTEST。
pub const WM_NCHITTEST: u32 = 0x0084;
/// WM_SETCURSOR。
pub const WM_SETCURSOR: u32 = 0x0020;
pub use super::hit::HTCLIENT;
/// WM_MOUSEACTIVATE。
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
/// MA_ACTIVATE。
pub(super) const MA_ACTIVATE: u32 = 1;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 0x0008;
/// 二度押しの時間 (GetDoubleClickTime の既定、ミリ秒)。
const DOUBLE_CLICK_TIME: u32 = 500;
/// 二度押しの範囲の半分 (SM_CXDOUBLECLK・SM_CYDOUBLECLK の既定 4 の半分)。
const DOUBLE_CLICK_HALF: i32 = 2;
/// 一度の GetMessageA の中で、待ちが解けてから取り出し直す回数の上限 (古い知らせを一度捨てる分と、
/// 遅れたマウスの動きを積む分)。
const RETRIES: u32 = 5;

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
    /// 子の上で押したボタンの、親への WM_PARENTNOTIFY と子への WM_MOUSEACTIVATE の終わりを待つ。
    Pressing {
        /// 入力の番号。
        serial: u64,
        /// WM_NCHITTEST の答え。
        hit: Hit,
    },
    /// WM_SETCURSOR の戻りを待つ。
    Cursoring {
        /// 入力の番号。
        serial: u64,
        /// WM_NCHITTEST の答え。
        hit: Hit,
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
    /// - 後: 初めから選ぶ取り出し @test(the_input_scenario_matches_windows)
    #[must_use]
    pub const fn new(msg: Va, filter: Filter, how: How) -> Retrieve {
        Retrieve { msg, filter, how, stage: Stage::Fresh }
    }

    /// # 契約
    /// - 後: 取り除く取り出し (GetMessage か、PM_REMOVE の PeekMessage) か
    const fn removes(self) -> bool {
        match self.how {
            How::Get => true,
            How::Peek { remove } => remove,
        }
    }

    /// # 契約
    /// - 後: 段階を `stage` にした取り出し
    const fn at(self, stage: Stage) -> Retrieve {
        Retrieve { stage, ..self }
    }
}

/// 取り出したメッセージを書いて返す。書けなければ例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: メッセージを書き、GetMessage は WM_QUIT でないか、PeekMessage は TRUE を返す。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn deliver(ctx: &mut Ctx<'_, '_, User>, _thread: ThreadId, retrieve: Retrieve, message: Message) -> Result<Reply, End> {
    let eip = ctx.at().eip;
    let value = match retrieve.how {
        How::Get => u32::from(message.message != WM_QUIT),
        How::Peek { .. } => TRUE,
    };
    match abi::write_bytes(ctx.core().process, ctx.env(), retrieve.msg, &message.to_bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(eip, fault))),
    }
}

/// 手続きを呼ぶ (取り出しの続きとして)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ `End`
/// - 後: ウィンドウの手続きを、取り出しの続きとして呼ぶ答え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32, u32, u32, Retrieve) -> Result<Reply, End>)]
fn call(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Retrieve) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    let args = [hwnd.0, message, wparam, lparam].map(Arg::Value).to_vec();
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: Then::Retrieve(then) }))
}

/// 取り出す。
///
/// # 契約
/// - 拒む: キューを作れない、資源が足りない、待ちが何も無いのに解け続ける、または続きを扱えなければ `End`
/// - 後: 送られた段、投函、入力、描き直し、タイマーの順に一つ取り出す。無ければ PeekMessage は 0 (番号の範囲が無ければ hwnd と共に「列が空」の印を立てる)、GetMessage は待つ @test(the_input_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後や待ちを始めた後で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 送られた段、投函、入力、WM_PAINT、WM_TIMER の順 (Windows 実機の順) @test(the_input_scenario_matches_windows)
pub(crate) fn retrieve_with(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    let fresh = retrieve.at(Stage::Fresh);
    for _ in 0..RETRIES {
        let now = ctx.now();
        super::msg::ensure_queue_in(ctx, thread)?;
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        queue.changes.checked(retrieve.how, fresh.filter, now);
        if let Some(step) = queue.incoming.pop_front() {
            return seq::run(ctx, thread, vec![step], Done::Retrieve(fresh));
        }
        if let Some(message) = ctx.dll_mut().take_posted(thread, fresh.filter, fresh.removes(), now) {
            return deliver(ctx, thread, fresh, message);
        }
        let (user, _, env) = ctx.parts();
        super::input::late::overdue(user, env)?;
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        queue.aim_keys();
        super::input::aim_buttons(ctx.dll_mut(), thread)?;
        let queue = ctx.dll().queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
        if let Some(entry) = queue.input().iter().find(|entry| fresh.filter.accepts(entry.message.hwnd, entry.message.message)).copied() {
            return input(ctx, thread, fresh, entry);
        }
        if let Some(message) = paint(ctx, thread, fresh.filter, now) {
            return deliver(ctx, thread, fresh, message);
        }
        let (user, _, env) = ctx.parts();
        if super::input::late::idle(user, env, thread)? {
            continue;
        }
        if let Some(message) = ctx.dll_mut().take_timer(thread, fresh.filter, fresh.removes(), now) {
            return deliver(ctx, thread, fresh, message);
        }
        if let How::Peek { .. } = retrieve.how {
            // 番号の範囲の無い選び方で取り出せるものが無いと分かったら、同じ hwnd のゲストの PeekMessageA が境界を出ずに答える印を立てる。
            if let Some(window) = super::peek::armed_window(fresh.filter) {
                super::peek::arm(ctx, thread, fresh.filter, window)?;
            }
            return Ok(Reply::Return(0));
        }
        super::msg::ensure_queue_in(ctx, thread)?;
        let wake = super::msg::queue(ctx.dll_mut(), thread)?.wake;
        let deadline = ctx.dll().next_due(thread, fresh.filter).map_or(Deadline::Never, Deadline::At);
        match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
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
/// - 拒む: 描き直しの要る見えるウィンドウが無ければ `None`
/// - 後: そのスレッドの描き直しの要る見えるウィンドウの WM_PAINT (取り除かない)
fn paint(ctx: &Ctx<'_, '_, User>, thread: ThreadId, filter: Filter, now: Instant) -> Option<Message> {
    let (hwnd, _) = ctx.dll().windows.iter().find(|(hwnd, window)| window.thread == thread && super::family::shown(ctx.dll(), **hwnd) && !window.update.is_empty() && filter.accepts(hwnd.0, WM_PAINT))?;
    Some(Message { hwnd: hwnd.0, message: WM_PAINT, wparam: 0, lparam: 0, time: TickCount::at(now), pt: ctx.dll().desktop.cursor })
}

/// 入力 `entry` の点で、マウスを通すと見なしたコントロールの手続きが、どれも差し替えられていないか。
///
/// # 契約
/// - 拒む: [`super::control::own_control`] の拒むもの
/// - 後: 点を含む、マウスを通す見える兄弟か子が全て元の手続きなら真 @test(sake::guests ctlinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きの入口を足した後で止まる
fn through_is_own(ctx: &mut Ctx<'_, '_, User>, entry: &Queued) -> Result<bool, End> {
    for hwnd in ctx.dll().seen_through(Hwnd(entry.message.hwnd), entry.message.pt) {
        if super::control::own_control(ctx, hwnd)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 入力のメッセージ。マウスとホイールは当たりを確かめてから。
///
/// # 契約
/// - 前: `entry` はスレッドの入力の列にある @caller
/// - 拒む: 入力を扱えなければ `End`
/// - 後: キーと WM_MOUSELEAVE と捕まえたマウスはその場で取り出す。他のマウスとホイールは WM_NCHITTEST を送って当たりを確かめる答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
fn input(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, entry: Queued) -> Result<Reply, End> {
    match entry.kind {
        Kind::Key { .. } | Kind::Leave | Kind::Mouse { captured: true, .. } => finish(ctx, thread, retrieve, entry.serial, Hit::Client),
        Kind::Mouse { captured: false, .. } if !through_is_own(ctx, &entry)? => Err(unsupported("GetMessageA", User32Case::MouseOverChild)),
        Kind::Mouse { captured: false, .. } => call(ctx, Hwnd(entry.message.hwnd), WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
        Kind::Wheel { hit } => call(ctx, hit, WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
    }
}

/// 取り出しの途中で始めた列 ([`press_steps`] か、他から送られた処理) が終わった。
///
/// # 契約
/// - 拒む: [`retrieve_with`] か [`returned`] の拒むもの
/// - 後: 押したボタンの列の後なら WM_SETCURSOR へ進み、他は初めから選ぶ @test(sake::guests ctlinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 続きの途中で止まる
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    match retrieve.stage {
        Stage::Pressing { .. } => returned(ctx, thread, retrieve, MA_ACTIVATE),
        Stage::Fresh | Stage::Hitting { .. } | Stage::Cursoring { .. } => retrieve_with(ctx, thread, retrieve),
    }
}

/// 取り出しの途中で呼んだ手続きが戻った。
///
/// # 契約
/// - 拒む: 取り出しの途中でない、下のウィンドウへ通す当たり (HTTRANSPARENT)、または続きを扱えなければ `End`
/// - 後: 入力が既に無ければ選び直す。当たりを確かめたら、取り除かないなら二度押しを見て返し、取り除くならホイールはそのまま、子の上で押したボタンは [`press_steps`] を始め、他は (ボタンのメッセージなら最後のエラーを 0 にして、guest/dlgspy.golden の window.down) WM_SETCURSOR を送る。カーソルを決めたら取り出す @test(the_input_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる @test(an_unmappable_host_failure_stops_the_run)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, result: u32) -> Result<Reply, End> {
    let serial = match retrieve.stage {
        Stage::Fresh => return Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } | Stage::Pressing { serial, .. } | Stage::Cursoring { serial, .. } => serial,
    };
    let found = ctx.dll().queues.get(&thread).and_then(|queue| queue.input().iter().find(|entry| entry.serial == serial)).copied();
    // 手続きの中で入力が取り出された。初めから選び直す。
    let Some(entry) = found else { return retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)) };
    match retrieve.stage {
        Stage::Fresh => Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } => {
            let hit = Hit::of(result);
            if hit == Hit::Transparent && thread_window_below(ctx, thread, &entry) {
                return Err(unsupported("GetMessageA", User32Case::HitTransparent));
            }
            let wheel = matches!(entry.kind, Kind::Wheel { .. });
            match (entry.kind, retrieve.removes()) {
                (Kind::Wheel { .. }, true) => finish(ctx, thread, retrieve, serial, hit),
                // 条件は腕の中で判定する (同じ種類を条件の有無で二度分けると Flux が内部の誤りで止まる、docs/flux.md)。
                (Kind::Key { .. } | Kind::Mouse { .. } | Kind::Wheel { .. }, false) => {
                    if hit.fate(wheel) == Fate::Discard {
                        return finish(ctx, thread, retrieve, serial, hit);
                    }
                    let message = double_click(ctx, thread, &entry, hit).unwrap_or(entry.message);
                    deliver(ctx, thread, retrieve, hit.message(message))
                }
                (Kind::Leave, _) => Err(state("当たりを確かめない WM_MOUSELEAVE の当たりの戻り")),
                (Kind::Key { .. } | Kind::Mouse { .. }, true) => {
                    if !hit.sets_cursor() {
                        return finish(ctx, thread, retrieve, serial, hit);
                    }
                    if let Kind::Mouse { button: Some((_, true)), .. } = entry.kind
                        && let Some(steps) = press_steps(ctx.dll(), &entry, hit)
                    {
                        return seq::run(ctx, thread, steps, Done::Retrieve(retrieve.at(Stage::Pressing { serial, hit })));
                    }
                    if let Kind::Mouse { button: Some(_), .. } = entry.kind {
                        ctx.set_last_error(crate::win::error::WinError::SUCCESS)?;
                    }
                    set_cursor(ctx, retrieve, &entry, hit)
                }
            }
        }
        Stage::Pressing { hit, .. } => set_cursor(ctx, retrieve, &entry, hit),
        Stage::Cursoring { serial, hit } => finish(ctx, thread, retrieve, serial, hit),
    }
}

/// 当たりの確かめた入力 `entry` の宛先へ WM_SETCURSOR を送る。
///
/// # 契約
/// - 拒む: [`call`] の拒むもの
/// - 後: 宛先と、当たりと番号の lParam の WM_SETCURSOR を、取り出しの続きとして呼ぶ答え @test(the_input_scenario_matches_windows)
/// - 失敗: 何も変えない
fn set_cursor(ctx: &Ctx<'_, '_, User>, retrieve: Retrieve, entry: &Queued, hit: Hit) -> Result<Reply, End> {
    let hwnd = Hwnd(entry.message.hwnd);
    let lparam = entry.message.message << 16 | (hit.code() & 0xFFFF);
    call(ctx, hwnd, WM_SETCURSOR, hwnd.0, lparam, retrieve.at(Stage::Cursoring { serial: entry.serial, hit }))
}

/// 子の上で押したボタン `entry` の、WM_SETCURSOR の前の段。
///
/// Windows 実機 (guest/ctlinput.golden の check.down・ok.down): 最後のエラーを 0 にし、親へ WM_PARENTNOTIFY (ボタンの番号、親の
/// クライアントの点) を、子へ WM_MOUSEACTIVATE (いちばん上の親、当たりと番号) を送る。活性のウィンドウそのものの上で押したときは送らない。
///
/// # 契約
/// - 拒む: 宛先が子でなければ `None`
/// - 後: 上の順の段 @test(sake::guests ctlinput::the_default_host_matches_windows)
fn press_steps(user: &User, entry: &Queued, hit: Hit) -> Option<Vec<Step>> {
    let hwnd = Hwnd(entry.message.hwnd);
    let parent = user.parent_of(hwnd)?;
    let origin = user.window(parent.0)?.client;
    let activate = Send {
        hwnd,
        message: WM_MOUSEACTIVATE,
        wparam: Param::Value(user.root(hwnd)?.0),
        lparam: Param::Value(entry.message.message << 16 | (hit.code() & 0xFFFF)),
        check: Check::Equals(MA_ACTIVATE),
    };
    Some(vec![
        Step::Succeed,
        Step::Send(Send::values(parent, super::child::WM_PARENTNOTIFY, entry.message.message, point_lparam(origin.to_client(entry.message.pt)))),
        Step::Send(activate),
    ])
}

/// 当たりの確かめた入力の下 (同じ点) に、同じスレッドの別の見えるウィンドウがあるか。
///
/// # 契約
/// - 後: 入力の宛先と違う、同じスレッドの見えるウィンドウで、その矩形が入力の点を含むものがあれば真
fn thread_window_below(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued) -> bool {
    let pt = entry.message.pt;
    ctx.dll().windows.iter().any(|(hwnd, window)| hwnd.0 != entry.message.hwnd && window.thread == thread && super::family::listed(window.family) && window.visible && window.window.contains(pt.x, pt.y))
}

/// 押したボタンが二度押しなら、二度押しのメッセージ。
///
/// # 契約
/// - 拒む: 押したボタンでない、ウィンドウかキューか前の押しが無い、またはクライアントの当たりでクラスが二度押しを受けないか、時間か位置かボタンかウィンドウが違えば `None`
/// - 後: 二度押しのメッセージ (押しのメッセージの番号 + 2)。クライアントの外の当たりはクラスによらない
fn double_click(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued, hit: Hit) -> Option<Message> {
    let Kind::Mouse { button: Some((pressed, true)), .. } = entry.kind else { return None };
    let window = ctx.dll().window(entry.message.hwnd)?;
    let style = ctx.dll().local.classes.get(&window.atom).map_or(0, |class| class.style);
    let click = ctx.dll().queues.get(&thread)?.click?;
    let near = |a: i32, b: i32| a.saturating_sub(DOUBLE_CLICK_HALF) <= b && b < a.saturating_add(DOUBLE_CLICK_HALF);
    let quick = entry.message.time.get().wrapping_sub(click.time.get()) <= DOUBLE_CLICK_TIME;
    let same = click.button == pressed && click.hwnd.0 == entry.message.hwnd && near(click.pt.x, entry.message.pt.x) && near(click.pt.y, entry.message.pt.y);
    // システムの Button は二度押しを受けるクラス (guest/dlgspy.golden の check.double・ok.double)。
    let button = matches!(&window.role, super::Role::Control(control) if matches!(control.kind, super::control::Kind::PushButton { .. } | super::control::Kind::CheckBox { .. }));
    let accepts = match hit {
        Hit::Client | Hit::Transparent => button || style & CS_DBLCLKS != 0,
        Hit::Outside(_) => true,
    };
    (accepts && quick && same).then_some(Message { message: entry.message.message.wrapping_add(2), ..entry.message })
}

/// 入力のメッセージを取り除いて返す。同期のキーの状態と二度押しの記録を変える。当たりが捨てるものなら、
/// 取り除かない取り出しでも列から外して、次を選び直す。
///
/// # 契約
/// - 拒む: キューか入力のメッセージが無い、または書けなければ `End`
/// - 後: 取り除くか捨てるなら入力の列から外し、同期のキーの状態と二度押しの記録を変える。捨てるなら初めから選び直し、他はメッセージを書いて返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列から外した後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u64, Hit) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, serial: u64, hit: Hit) -> Result<Reply, End> {
    let queue = ctx.dll().queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let entry = queue.input().iter().find(|entry| entry.serial == serial).copied().ok_or(state("入力のメッセージが無い"))?;
    let fate = hit.fate(matches!(entry.kind, Kind::Wheel { .. }));
    if !retrieve.removes() && fate == Fate::Deliver {
        return deliver(ctx, thread, retrieve, hit.message(entry.message));
    }
    let double = double_click(ctx, thread, &entry, hit);
    let queue = ctx.dll_mut().queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))?;
    queue.remove_input(serial);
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
    match fate {
        Fate::Deliver => deliver(ctx, thread, retrieve, hit.message(message)),
        Fate::Discard => retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)),
    }
}
