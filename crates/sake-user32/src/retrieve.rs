//! メッセージを取り出す (GetMessageA・PeekMessageA)。
//!
//! 順は、他から送られた処理 (活性化の変化)、投函したメッセージ、WM_QUIT、入力のメッセージ、
//! 描き直しの WM_PAINT、キャレットの点滅の WM_SYSTIMER、期限を過ぎたタイマ。マウスとホイールの入力は、見るたびにカーソルの下の
//! ウィンドウへ WM_NCHITTEST を送り、取り除くときは続けて WM_SETCURSOR を送る (ホイールは
//! 送らない)。二度押しは取り除くときに判定する (CS_DBLCLKS のクラス、前の押下から 500 ミリ秒
//! 以内、前の位置を中心とする 4×4 の中)。取り除いたキーとボタンのメッセージで同期のキーの状態を
//! 変える (Windows 実機: guest/input.golden)。

pub use sake_user32_core::dispatching::WM_PAINT;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::cases::User32Case;
use crate::then::Wait;
use sake::win::ctx::Ctx;
use crate::User;
use kome::{Deadline, Interruptible, Instant, ThreadId, WaitMode, WaitStart};

mod deliver;
mod hitting;
mod out;
mod through;
mod press;

pub(super) use deliver::taken;
use deliver::{Carried, PLAIN, deliver};
use hitting::finish;
pub(crate) use hitting::returned;
use through::through_is_own;

pub use out::Out;
use super::hit::Hit;
use super::input::{Kind, Queued, point_lparam};
use super::seq::{self, Done};
use sake_user32_core::changes::{MessageRange, QS_PAINT, covered};
use super::{Filter, Hwnd, Message, TickCount};
use sake_user32_core::retrieving::Taken;
use sake::end::{End, or_limit};
use sake::win::api::unsupported;
use crate::then::UserThen;
use sake::win::callback::Arg;
use sake::win::{Reply, state};

/// WM_NCHITTEST。
pub use sake_user32_core::wm::WM_NCHITTEST;
/// WM_MOUSEACTIVATE。
pub use sake_user32_core::wm::WM_MOUSEACTIVATE;
/// `WM_MOUSEACTIVATE` の答え。窓を手前に出し、マウスの通知も捨てない。
pub const MA_ACTIVATE: u32 = 1;
/// WM_SETCURSOR。
pub use sake_user32_core::wm::WM_SETCURSOR;
pub use super::hit::HTCLIENT;
pub(super) use sake_user32_core::fixed::DOUBLE_CLICK_TIME;
/// 一度の GetMessageA の中で、待ちが解けてから取り出し直す回数の上限 (古い知らせを一度捨てる分と、
/// 遅れたマウスの動きを積む分)。
const RETRIES: u32 = 5;

/// 取り出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 初めから選ぶ。
    Fresh,
    /// WM_NCHITTEST の戻りを待つ。
    Hitting {
        /// 入力の番号。
        serial: u64,
    },
    /// WM_MOUSEACTIVATE の戻りを待つ。
    Activating {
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
    /// ShowWindowAsync の見せる・隠すを行う列の後で、同じ取り出しを続ける。列を見た印は降ろし直さない: 見せて立った
    /// QS_PAINT は新しい印のまま残る (Windows 実機 guest/showasync.golden の other.owner.after)。
    Shown,
}

/// 取り出しの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Retrieve {
    /// メッセージの渡し先。
    pub out: Out,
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
    pub const fn new(out: Out, filter: Filter, how: How) -> Retrieve {
        Retrieve { out, filter, how, stage: Stage::Fresh }
    }

    /// 取り除く取り出し (GetMessage か、PM_REMOVE の PeekMessage) か。
    const fn removes(self) -> bool {
        match self.how {
            How::Get => true,
            How::Peek { remove } => remove,
        }
    }

    /// 取り出したメッセージを列に残すか。
    const fn taken(self) -> Taken {
        match self.how {
            How::Get | How::Peek { remove: true } => Taken::Removed,
            How::Peek { remove: false } => Taken::Left,
        }
    }

    /// 段階を `stage` にした取り出し。
    const fn at(self, stage: Stage) -> Retrieve {
        Retrieve { stage, ..self }
    }
}

/// 手続きを呼ぶ (取り出しの続きとして)。
fn call(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Retrieve) -> Result<Reply, End> {
    super::api::send(ctx, hwnd, message, Arg::Value(wparam), Arg::Value(lparam), UserThen::Retrieve(then).then())
}

/// 取り出す。
///
/// # 契約
/// - 拒む: キューを作れない、資源が足りない、待ちが何も無いのに解け続ける、または続きを扱えなければ `End`
/// - 後: 送られた段、投函、入力、描き直し、タイマーの順に一つ取り出す。無ければ PeekMessage は 0 (番号の範囲が無ければ hwnd と共に「列が空」の印を立てる)、GetMessage は待つ @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる ctx — キューを作った後や待ちを始めた後で止まる @test(an_unmappable_host_failure_stops_the_run)
/// - 順序: 送られた段、投函、入力、WM_PAINT、WM_SYSTIMER、WM_TIMER の順 (Windows 実機の順) @test(the_input_scenario_matches_windows)
pub(crate) fn retrieve_with(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    let fresh = retrieve.at(Stage::Fresh);
    let mut resumed = retrieve.stage == Stage::Shown;
    for _ in 0..RETRIES {
        let now = ctx.now();
        super::msg::ensure_queue_in(ctx, thread)?;
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        if !std::mem::take(&mut resumed) {
            queue.looked(fresh.filter.range, now);
            if covered(fresh.filter.range.map(MessageRange::from)) & QS_PAINT != 0 {
                super::msgstate::painted_noticed(ctx.dll_mut(), thread);
            }
        }
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        queue.read = super::hung::Read::at(now);
        if let Some(step) = queue.next_incoming() {
            return seq::run(ctx, thread, vec![step], Done::Retrieve(fresh));
        }
        if let Some(message) = ctx.dll_mut().take_posted(thread, fresh.filter, fresh.removes(), now) {
            return deliver(ctx, thread, fresh, message, PLAIN);
        }
        if let Some(show) = ctx.dll_mut().next_show(thread) {
            return seq::run(ctx, thread, vec![show], Done::Retrieve(retrieve.at(Stage::Shown)));
        }
        let (user, _, env) = ctx.parts();
        super::input::late::overdue(user, env)?;
        let queue = super::msg::queue(ctx.dll_mut(), thread)?;
        queue.aim_keys();
        super::input::aim_buttons(ctx.dll_mut(), thread)?;
        let queue = ctx.dll().queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
        if let Some(entry) = queue.input().iter().find(|entry| fresh.filter.accepts(Hwnd(entry.message.hwnd), entry.message.message)).copied() {
            return input(ctx, thread, fresh, entry);
        }
        if let Some(message) = paint(ctx, thread, fresh.filter, now) {
            return deliver(ctx, thread, fresh, message, PLAIN);
        }
        let (user, _, env) = ctx.parts();
        if super::input::late::idle(user, env, thread)? {
            continue;
        }
        if let Some((hwnd, draws)) = super::flash::beat(ctx.dll_mut(), thread, now) {
            match draws {
                Some(lit) => {
                    let step = seq::Step::Send(seq::Send::values(hwnd, seq::Words { message: super::input::WM_NCACTIVATE, wparam: u32::from(lit), lparam: 0 }));
                    return seq::run(ctx, thread, vec![step], Done::Retrieve(retrieve.at(Stage::Shown)));
                }
                None => continue,
            }
        }
        if let Some(message) = super::control::pressing::take_system(ctx.dll_mut(), thread, fresh.filter, fresh.removes(), now) {
            return deliver(ctx, thread, fresh, message, PLAIN);
        }
        if let Some(message) = ctx.dll_mut().take_timer(thread, fresh.filter, fresh.removes(), now) {
            return deliver(ctx, thread, fresh, message, PLAIN);
        }
        if fresh.out == Out::Menu
            && let Some(step) = super::menu::tracking::idle(ctx.dll_mut(), thread)
        {
            return seq::run(ctx, thread, vec![step], Done::Retrieve(fresh));
        }
        if let How::Peek { .. } = retrieve.how {
            // 番号の範囲の無い選び方で取り出せるものが無いと分かったら、同じ hwnd のゲストの PeekMessageA が境界を出ずに答える印を立てる。
            if let Some(window) = super::peek::armed_window(fresh.filter) {
                super::peek::arm(ctx, thread, fresh.filter, window)?;
            }
            return Ok(Reply::Return(0));
        }
        if let Out::Dialog(hwnd) = fresh.out
            && let Some(reply) = super::dialog::modal::idle(ctx, thread, hwnd)?
        {
            return Ok(reply);
        }
        super::msg::ensure_queue_in(ctx, thread)?;
        let wake = super::msg::queue(ctx.dll_mut(), thread)?.wake;
        let timer = ctx.dll().next_due(thread, fresh.filter);
        let flash = ctx.dll().flashes.next(thread, &ctx.dll().windows).map(|(due, _)| due);
        let timer = timer.into_iter().chain(flash).min();
        let deadline = timer.map(Deadline::At).absent(Absent::Unset, Deadline::Never);
        match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => {
                let queue = super::msg::queue(ctx.dll_mut(), thread)?;
                queue.read.wait();
                // 待つと、MsgWaitForMultipleObjects の残した列の合図は取られる (guest/msgwaitall.golden の stale.get)。
                queue.lit = false;
                return Ok(Wait::Message { out: fresh.out, filter: fresh.filter }.block(ctx));
            }
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("GetMessageA の待ちが何も無いのに解け続けた"))
}

/// 描き直しの要る、見えるウィンドウの WM_PAINT (取り除かない。描き直すまで作り続ける)。
/// 二つ以上あれば、親を子より先に、兄弟を Z 順の上から見て最初のもの (Windows 実機 guest/childseen.golden・sfxpress.golden: 番号の
/// 順ではなく、後から作って上に置いた RichEdit がコンボボックスより先)。
///
/// # 契約
/// - 拒む: 描き直しの要る見えるウィンドウが無ければ `None`
/// - 後: そのスレッドの描き直しの要る見えるウィンドウの WM_PAINT (取り除かない) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
fn paint(ctx: &Ctx<'_, '_, User>, thread: ThreadId, filter: Filter, now: Instant) -> Option<Message> {
    let user = ctx.dll();
    let due = |hwnd: Hwnd| user.windows.get(&hwnd).is_some_and(|window| {
        window.thread == thread && user.awaits_paint(hwnd) && filter.accepts(hwnd, WM_PAINT) && user.windows.shown(hwnd)
    });
    let mut waiting = user.windows.keys().copied().filter(|hwnd| due(*hwnd));
    let first = waiting.next()?;
    let hwnd = if waiting.next().is_none() { first } else {
        user.desktop.stack.front_first().iter().find_map(|top| core::iter::once(*top).chain(user.windows.visible_descendants(*top)).find(|hwnd| due(*hwnd))).absent(Absent::NotFound, first)
    };
    Some(Message { hwnd: hwnd.0, message: WM_PAINT, wparam: 0, lparam: 0, time: TickCount::at(now), pt: user.desktop.cursor })
}

/// 入力のメッセージ。マウスとホイールは当たりを確かめてから。
fn input(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, entry: Queued) -> Result<Reply, End> {
    // 届いた後で宛先のウィンドウが捕まえたマウスも、捕まえたものと同じ (押しで捕まえるボタンの離し。Windows 実機 guest/dxclick.golden の cancel)。
    let holds = ctx.dll().desktop.capture == Some(Hwnd(entry.message.hwnd));
    match entry.kind {
        Kind::Key { .. } | Kind::Leave | Kind::Raw(_) => finish(ctx, thread, retrieve, entry.serial, Hit::Client),
        Kind::Mouse { captured, .. } if captured || holds => finish(ctx, thread, retrieve, entry.serial, Hit::Client),
        Kind::Mouse { .. } if !through_is_own(ctx.dll(), &entry) => Err(unsupported("GetMessageA", User32Case::MouseOverChild)),
        Kind::Mouse { .. } => call(ctx, Hwnd(entry.message.hwnd), WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
        Kind::Wheel { hit } => call(ctx, hit, WM_NCHITTEST, 0, point_lparam(entry.message.pt), retrieve.at(Stage::Hitting { serial: entry.serial })),
    }
}

/// 取り出しの途中で始めた列 ([`press_steps`] か、他から送られた処理) が終わった。
///
/// # 契約
/// - 拒む: [`retrieve_with`] か [`returned`] の拒むもの
/// - 後: 押したボタンの列の後なら WM_SETCURSOR へ進み、他は初めから選ぶ @test(sake::guests ctlinput::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve) -> Result<Reply, End> {
    match retrieve.stage {
        Stage::Activating { .. } => returned(ctx, thread, retrieve, MA_ACTIVATE),
        Stage::Fresh | Stage::Shown | Stage::Hitting { .. } | Stage::Cursoring { .. } => retrieve_with(ctx, thread, retrieve),
    }
}
