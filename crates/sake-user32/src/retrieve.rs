//! メッセージを取り出す (GetMessageA・PeekMessageA)。
//!
//! 順は、他から送られた処理 (活性化の変化)、投函したメッセージ、WM_QUIT、入力のメッセージ、
//! 描き直しの WM_PAINT、キャレットの点滅の WM_SYSTIMER、期限を過ぎたタイマ。マウスとホイールの入力は、見るたびにカーソルの下の
//! ウィンドウへ WM_NCHITTEST を送り、取り除くときは続けて WM_SETCURSOR を送る (ホイールは
//! 送らない)。二度押しは取り除くときに判定する (CS_DBLCLKS のクラス、前の押下から 500 ミリ秒
//! 以内、前の位置を中心とする 4×4 の中)。取り除いたキーとボタンのメッセージで同期のキーの状態を
//! 変える (Windows 実機: guest/input.golden)。

use crate::seq::Words;
use crate::api::procedure_args;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_num::Clamped;
use crate::cases::User32Case;
use crate::then::Wait;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, Instant, ThreadId, WaitMode, WaitStart};

use super::hit::{Fate, Hit};
use super::input::raw::Raw;
use super::input::{Kind, Queued, point_lparam};
use sake_user32_core::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use super::seq::{self, Check, Done, Param, Send, Step};
use sake_user32_core::changes::{MessageRange, QS_PAINT, covered};
use super::queue::Last;
use super::{Filter, Hwnd, Message, TickCount, WM_QUIT};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::host::{Button, Vk};
use sake::win::api::{TRUE, unsupported};
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use sake::win::error::WinError;
use sake::win::{Reply, access_violation, state};

/// WM_PAINT。
pub const WM_PAINT: u32 = 0x000F;
/// WM_NCHITTEST。
pub const WM_NCHITTEST: u32 = 0x0084;
/// WM_MOUSEACTIVATE。
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
/// `WM_MOUSEACTIVATE` の答え。窓を手前に出し、マウスの通知も捨てない。
pub const MA_ACTIVATE: u32 = 1;
/// WM_SETCURSOR。
pub const WM_SETCURSOR: u32 = 0x0020;
pub use super::hit::HTCLIENT;
/// CS_DBLCLKS。
const CS_DBLCLKS: u32 = 0x0008;
/// 二度押しの時間 (GetDoubleClickTime の既定、ミリ秒)。
pub(super) const DOUBLE_CLICK_TIME: u32 = 500;
/// 二度押しの範囲の半分 (SM_CXDOUBLECLK・SM_CYDOUBLECLK の既定 4 の半分)。
const DOUBLE_CLICK_HALF: i32 = 2;
/// 一度の GetMessageA の中で、待ちが解けてから取り出し直す回数の上限 (古い知らせを一度捨てる分と、
/// 遅れたマウスの動きを積む分)。
const RETRIES: u32 = 5;

/// 取り出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum How {
    /// GetMessageA (無ければ待つ)。
    #[save(1)]
    Get,
    /// PeekMessageA。
    #[save(2)]
    Peek {
        /// 取り除くか (PM_REMOVE)。
        #[save(1)]
        remove: bool,
    },
}

/// 入力のメッセージの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 初めから選ぶ。
    #[save(1)]
    Fresh,
    /// WM_NCHITTEST の戻りを待つ。
    #[save(2)]
    Hitting {
        /// 入力の番号。
        #[save(1)]
        serial: u64,
    },
    /// WM_MOUSEACTIVATE の戻りを待つ。
    #[save(3)]
    Activating {
        /// 入力の番号。
        #[save(1)]
        serial: u64,
        /// WM_NCHITTEST の答え。
        #[save(2)]
        hit: Hit,
    },
    /// WM_SETCURSOR の戻りを待つ。
    #[save(4)]
    Cursoring {
        /// 入力の番号。
        #[save(1)]
        serial: u64,
        /// WM_NCHITTEST の答え。
        #[save(2)]
        hit: Hit,
    },
    /// ShowWindowAsync の見せる・隠すを行う列の後で、同じ取り出しを続ける。列を見た印は降ろし直さない: 見せて立った
    /// QS_PAINT は新しい印のまま残る (Windows 実機 guest/showasync.golden の other.owner.after)。
    #[save(5)]
    Shown,
}

/// 取り出したメッセージの渡し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Out {
    /// ゲストの MSG。
    #[save(1)]
    Guest(#[save(1)] Va),
    /// モーダルのダイアログのメッセージの輪 ([`super::dialog::modal`])。
    #[save(2)]
    Dialog(#[save(1)] Hwnd),
    /// 開いたメニューの追跡の輪 ([`super::menu::tracking`])。
    #[save(3)]
    Menu,
    /// ボタンが離れるのを待つ一覧の輪 ([`super::inherited::listview`])。
    #[save(4)]
    Press(#[save(1)] Hwnd),
}

/// 取り出しの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Retrieve {
    /// メッセージの渡し先。
    #[save(1)]
    pub out: Out,
    /// 選び方。
    #[save(2)]
    pub filter: Filter,
    /// 取り出し方。
    #[save(3)]
    pub how: How,
    /// 入力の段。
    #[save(4)]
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

    /// 段階を `stage` にした取り出し。
    const fn at(self, stage: Stage) -> Retrieve {
        Retrieve { stage, ..self }
    }
}

/// 取り出したメッセージと一緒に列へ覚えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Carried {
    /// 付け足しの値 (GetMessageExtraInfo)。
    extra: u32,
    /// 取り除いた WM_INPUT のハンドルと中身 (GetRawInputData)。
    raw: Option<(u32, Raw)>,
}

/// 入力でないメッセージ: 付け足しの値は 0 (guest/rawmsg.golden の extra.noremove・extra.remove・extra.timer)。
const PLAIN: Carried = Carried { extra: 0, raw: None };

/// RegisterWindowMessage の返す番号の最も小さいもの。
const FIRST_REGISTERED: u32 = 0xC000;
/// RegisterWindowMessage の返す番号の最も大きいもの。
const LAST_REGISTERED: u32 = 0xFFFF;

/// メッセージ `message` を渡した後で、最後のエラーを 0 にするか。Windows 実機 (guest/charmsg.golden・guest/takeerr.golden): 四つの関数の
/// どれも、WM_CHAR か、RegisterWindowMessage の番号のメッセージを取り除いたときだけ 0 にし、残して見たときと他のメッセージでは変えない
/// (ウィンドウの文字種も、ウィンドウ宛てかスレッド宛てかも関わらない)。
///
/// # 契約
/// - 後: 取り除いた WM_CHAR か登録したメッセージなら真 @kani(user_removed_char) @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests takeerr::the_default_host_matches_windows)
#[must_use]
pub(super) const fn clears_error(message: u32, removed: bool) -> bool {
    removed && matches!(message, super::input::api::WM_CHAR | FIRST_REGISTERED..=LAST_REGISTERED)
}

/// 取り出したメッセージを書いて返す。書けなければ例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: メッセージの時刻と位置と付け足しの値を覚え ([`Last`])、取り除く取り出しは前の WM_INPUT の中身を忘れる。渡し先がモーダルのダイアログならその輪へ渡す。ゲストならメッセージを書き、GetMessage は WM_QUIT でないか、PeekMessage は TRUE を返す ([`clears_error`] なら最後のエラーは 0)。書けなければ access violation @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests rawmsg::the_default_host_matches_windows)
fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, message: Message, carried: Carried) -> Result<Reply, End> {
    let queue = super::msg::queue(ctx.dll_mut(), thread)?;
    queue.last = Last::taken(message.time, message.pt, carried.extra);
    if retrieve.removes() {
        let raws = &mut ctx.dll_mut().raws;
        match carried.raw {
            Some(raw) => raws.insert(thread, raw),
            None => raws.remove(&thread),
        };
    }
    let msg = match retrieve.out {
        Out::Guest(msg) => msg,
        Out::Dialog(hwnd) => {
            if ctx.dll().local.hooks.fetches(thread) {
                return Err(unsupported("GetMessageA", User32Case::HookDialogLoop));
            }
            return super::dialog::modal::deliver(ctx, thread, hwnd, message);
        }
        Out::Menu => return super::menu::tracking::deliver(ctx, thread, message),
        Out::Press(hwnd) => return super::inherited::listview::deliver(ctx, thread, hwnd, message),
    };
    let eip = ctx.at().eip;
    if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), msg, &message.to_bytes()).or_fault()? {
        return Ok(Reply::Raise(access_violation(eip, fault)));
    }
    let taken = super::hook::Taken { msg: msg.get(), get: matches!(retrieve.how, How::Get), removed: retrieve.removes() };
    super::hook::fetched(ctx, thread, taken, message)
}

/// 書いたメッセージ `message` を返す: GetMessage は WM_QUIT でないか、PeekMessage は TRUE。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`clears_error`] なら最後のエラーは 0 @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests hookown::the_default_host_matches_windows)
pub(super) fn taken(ctx: &mut Ctx<'_, '_, User>, message: u32, get: bool, removed: bool) -> Result<Reply, End> {
    let value = if get { u32::from(message != WM_QUIT) } else { TRUE };
    if clears_error(message, removed) {
        return ctx.fail(WinError::SUCCESS, value);
    }
    Ok(Reply::Return(value))
}

/// 手続きを呼ぶ (取り出しの続きとして)。
fn call(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Retrieve) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?;
    let args = procedure_args(hwnd, message, Arg::Value(wparam), Arg::Value(lparam));
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: UserThen::Retrieve(then).then() }))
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
        if let Some((hwnd, draws)) = ctx.dll_mut().tick_flash(thread, now) {
            match draws {
                Some(lit) => {
                    let step = seq::Step::Send(seq::Send::values(hwnd, seq::Words { message: super::input::WM_NCACTIVATE, wparam: u32::from(lit), lparam: 0 }));
                    return seq::run(ctx, thread, vec![step], Done::Retrieve(retrieve.at(Stage::Shown)));
                }
                None => continue,
            }
        }
        if let Some(message) = super::control::caret::take_blink(ctx.dll_mut(), thread, fresh.filter, fresh.removes(), now) {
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
        let flash = ctx.dll().next_flash(thread).map(|(due, _)| due);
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
/// - 後: そのスレッドの描き直しの要る見えるウィンドウの WM_PAINT (取り除かない) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::wizard wizpaint_matches_japanese_windows)
fn paint(ctx: &Ctx<'_, '_, User>, thread: ThreadId, filter: Filter, now: Instant) -> Option<Message> {
    let user = ctx.dll();
    let due = |hwnd: Hwnd| user.windows.get(&hwnd).is_some_and(|window| {
        window.thread == thread && !window.update.is_empty() && filter.accepts(hwnd, WM_PAINT) && super::family::shown(user, hwnd)
    });
    let mut waiting = user.windows.keys().copied().filter(|hwnd| due(*hwnd));
    let first = waiting.next()?;
    let hwnd = if waiting.next().is_none() { first } else {
        user.desktop.stack.front_first().iter().find_map(|top| core::iter::once(*top).chain(super::family::visible_descendants(user, *top)).find(|hwnd| due(*hwnd))).absent(Absent::NotFound, first)
    };
    Some(Message { hwnd: hwnd.0, message: WM_PAINT, wparam: 0, lparam: 0, time: TickCount::at(now), pt: user.desktop.cursor })
}

/// 入力 `entry` の点で、マウスを通すと見なしたコントロールの手続きが、どれも差し替えられていないか。
///
/// # 契約
/// - 後: 点を含む、マウスを通す見える兄弟か子が全て元の手続きなら真 @test(sake::guests ctlinput::the_default_host_matches_windows)
fn through_is_own(user: &User, entry: &Queued) -> bool {
    for hwnd in user.seen_through(Hwnd(entry.message.hwnd), entry.message.pt) {
        if super::control::own_control(user, hwnd).is_none() {
            return false;
        }
    }
    true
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

/// 取り出しの途中で呼んだ手続きが戻った。
///
/// # 契約
/// - 拒む: 取り出しの途中でない、下のウィンドウへ通す当たり (HTTRANSPARENT)、MA_ACTIVATE でない WM_MOUSEACTIVATE の答え、または続きを扱えなければ `End`
/// - 後: 入力が既に無ければ選び直す。当たりを確かめたら、取り除かないなら二度押しを見て返し、取り除くならホイールはそのまま、他は (活性のウィンドウの子の上で押したなら WM_MOUSEACTIVATE を送って MA_ACTIVATE を受けてから、他のボタンのメッセージなら最後のエラーを 0 にしてから) WM_SETCURSOR を送る。カーソルを決めたら取り出す @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 取り出す途中で止まる @test(an_unmappable_host_failure_stops_the_run)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, result: u32) -> Result<Reply, End> {
    let serial = match retrieve.stage {
        Stage::Fresh | Stage::Shown => return Err(state("取り出しの途中でない手続きの戻り")),
        Stage::Hitting { serial } | Stage::Activating { serial, .. } | Stage::Cursoring { serial, .. } => serial,
    };
    let found = ctx.dll().queues.get(&thread).and_then(|queue| queue.input().iter().find(|entry| entry.serial == serial)).copied();
    // 手続きの中で入力が取り出された。初めから選び直す。
    let Some(entry) = found else { return retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)) };
    match retrieve.stage {
        Stage::Fresh | Stage::Shown => Err(state("取り出しの途中でない手続きの戻り")),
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
                    let message = double_click(ctx, thread, &entry, hit).absent(Absent::Declined, entry.message);
                    deliver(ctx, thread, retrieve, hit.message(message), Carried { extra: entry.extra, raw: None })
                }
                (Kind::Leave | Kind::Raw(_), _) => Err(state("当たりを確かめないメッセージの当たりの戻り")),
                (Kind::Key { .. } | Kind::Mouse { .. }, true) => {
                    if !hit.sets_cursor() {
                        return finish(ctx, thread, retrieve, serial, hit);
                    }
                    let hwnd = Hwnd(entry.message.hwnd);
                    // 活性のウィンドウの子の上で押すと、活性化を問う (活性のウィンドウそのものでは問わない: guest/nchit.golden)。
                    if matches!(entry.kind, Kind::Mouse { button: Some((_, true)), .. }) && ctx.dll().desktop.activation.active() != Some(hwnd) {
                        let steps = press_steps(ctx.dll(), &entry, hit)?;
                        return seq::run(ctx, thread, steps, Done::Retrieve(retrieve.at(Stage::Activating { serial, hit })));
                    }
                    // ボタンのメッセージは最後のエラーを 0 にする (guest/dlgspy.golden の window.down)。
                    if matches!(entry.kind, Kind::Mouse { button: Some(_), .. }) {
                        ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
                    }
                    set_cursor(ctx, retrieve, &entry, hit)
                }
            }
        }
        Stage::Activating { hit, .. } => {
            if result != MA_ACTIVATE {
                return Err(unsupported("GetMessageA", User32Case::MouseActivateAnswer));
            }
            set_cursor(ctx, retrieve, &entry, hit)
        }
        Stage::Cursoring { serial, hit } => finish(ctx, thread, retrieve, serial, hit),
    }
}

/// WM_MOUSEACTIVATE と WM_SETCURSOR の lParam: 下位は当たり、上位はマウスのメッセージ。
///
/// # 契約
/// - 後: 当たりの番号の下位 16 ビットと、メッセージの番号 @test(the_input_scenario_matches_windows)
const fn pointed(entry: &Queued, hit: Hit) -> u32 {
    entry.message.message << 16 | (hit.code() & 0xFFFF)
}

/// 活性のウィンドウの子の上で押したボタン `entry` の、WM_SETCURSOR の前の段。
///
/// Windows 実機 (guest/ctlinput.golden の check.down・ok.down): 最後のエラーを 0 にし、WS_EX_NOPARENTNOTIFY の無い子なら親へ
/// WM_PARENTNOTIFY (ボタンの番号、親のクライアントの点) を、子へ WM_MOUSEACTIVATE (いちばん上の親、当たりと番号) を送る。
/// ダイアログの項目 (WS_EX_NOPARENTNOTIFY) は知らせない (guest/dxclick.golden)。
///
/// # 契約
/// - 拒む: 宛先かその親が無ければ内部の不変条件の違反
/// - 後: 上の順の段 @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
fn press_steps(user: &User, entry: &Queued, hit: Hit) -> Result<Vec<Step>, End> {
    let missing = || state("押したウィンドウの一番上の親が無い");
    let hwnd = Hwnd(entry.message.hwnd);
    let root = user.root(hwnd).ok_or(missing())?;
    let mut steps = vec![Step::Succeed];
    if let Some(parent) = user.parent_of(hwnd)
        && user.window(hwnd.0).ok_or(missing())?.ex_style & super::input::WS_EX_NOPARENTNOTIFY == 0
    {
        let origin = user.window(parent.0).ok_or(missing())?.client();
        steps.push(Step::tell(parent, Words { message: super::child::WM_PARENTNOTIFY, wparam: entry.message.message, lparam: point_lparam(origin.to_client(entry.message.pt)) }));
    }
    steps.push(Step::Send(Send { hwnd, message: WM_MOUSEACTIVATE, wparam: Param::Value(root.0), lparam: Param::Value(pointed(entry, hit)), check: Check::Equals(MA_ACTIVATE) }));
    Ok(steps)
}

/// マウスの入力の宛先へ WM_SETCURSOR を送る (戻れば取り出す)。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ `End`
/// - 後: 手続きを、カーソルを決める段の続きとして呼ぶ答え @test(the_input_scenario_matches_windows)
fn set_cursor(ctx: &Ctx<'_, '_, User>, retrieve: Retrieve, entry: &Queued, hit: Hit) -> Result<Reply, End> {
    let hwnd = Hwnd(entry.message.hwnd);
    call(ctx, hwnd, WM_SETCURSOR, hwnd.0, pointed(entry, hit), retrieve.at(Stage::Cursoring { serial: entry.serial, hit }))
}

/// 当たりの確かめた入力の下 (同じ点) に、同じスレッドの別の見えるウィンドウがあるか。
fn thread_window_below(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued) -> bool {
    let pt = entry.message.pt;
    ctx.dll().windows.iter().any(|(hwnd, window)| hwnd.0 != entry.message.hwnd && window.thread == thread && super::family::listed(window.family) && window.visible() && window.window.contains(pt))
}

/// 時刻 `first` の押しの後の、時刻 `second` の押しが、二度押しと数える時間のうちか (時刻は 32 ビットで回る)。
///
/// # 契約
/// - 後: 間が [`DOUBLE_CLICK_TIME`] 以下なら真 @kani(user_double_click_time)
pub(super) const fn within_double_click(first: u32, second: u32) -> bool {
    second.wrapping_sub(first) <= DOUBLE_CLICK_TIME
}

/// 押したボタンが二度押しなら、二度押しのメッセージ。
fn double_click(ctx: &Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued, hit: Hit) -> Option<Message> {
    let Kind::Mouse { button: Some((pressed, true)), .. } = entry.kind else { return None };
    let window = ctx.dll().window(entry.message.hwnd)?;
    let style = ctx.dll().local.classes.get(&window.atom).map(|class| class.style).absent(Absent::NotFound, 0);
    let click = ctx.dll().queues.get(&thread)?.click?;
    let near = |a: i32, b: i32| a.saturating_sub(DOUBLE_CLICK_HALF) <= b && b < a.saturating_add(DOUBLE_CLICK_HALF);
    let quick = within_double_click(click.time.get(), entry.message.time.get());
    let same = click.button == pressed && click.hwnd.0 == entry.message.hwnd && near(click.pt.x, entry.message.pt.x) && near(click.pt.y, entry.message.pt.y);
    // システムの Button は二度押しを受けるクラス (guest/dlgspy.golden の check.double・ok.double)。
    let button = matches!(&window.role, super::Role::Control(control) if matches!(control.kind, super::control::Kind::PushButton { .. } | super::control::Kind::CheckBox { .. }));
    let accepts = match hit {
        // メニューの追跡の輪は、クラスによらず二度押しを受ける (guest/menubar.golden の bar.reclick)。
        Hit::Client | Hit::Transparent => button || style & CS_DBLCLKS != 0 || ctx.dll().tracks_menu(thread),
        Hit::Outside(_) => true,
    };
    (accepts && quick && same).then_some(Message { message: entry.message.message.wrapping_add(2), ..entry.message })
}

/// 入力のメッセージを取り除いて返す。同期のキーの状態と二度押しの記録を変える。当たりが捨てるものなら、
/// 取り除かない取り出しでも列から外して、次を選び直す。
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Retrieve, u64, Hit) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, serial: u64, hit: Hit) -> Result<Reply, End> {
    let queue = ctx.dll().queues.get(&thread).ok_or(state("メッセージの列が無い"))?;
    let entry = queue.input().iter().find(|entry| entry.serial == serial).copied().ok_or(state("入力のメッセージが無い"))?;
    let fate = hit.fate(matches!(entry.kind, Kind::Wheel { .. }));
    if !retrieve.removes() && fate == Fate::Deliver {
        return deliver(ctx, thread, retrieve, hit.message(entry.message), Carried { extra: entry.extra, raw: None });
    }
    let double = double_click(ctx, thread, &entry, hit);
    let queue = ctx.dll_mut().queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))?;
    queue.remove_input(serial);
    let message = double.absent(Absent::Declined, entry.message);
    match entry.kind {
        Kind::Key { side, down, packet } => {
            queue.keys.press_sync(Vk(u8::clamped(entry.message.wparam)), side, down);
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
        Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave | Kind::Raw(_) => {}
    }
    let raw = if let Kind::Raw(raw) = entry.kind { Some((entry.message.lparam, raw)) } else { None };
    match fate {
        Fate::Deliver => deliver(ctx, thread, retrieve, hit.message(message), Carried { extra: entry.extra, raw }),
        Fate::Discard => retrieve_with(ctx, thread, retrieve.at(Stage::Fresh)),
    }
}
