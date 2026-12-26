//! winmm のマルチメディアの時計 (`timeGetTime`・`timeBeginPeriod`・`timeEndPeriod`・`timeSetEvent`・
//! `timeKillEvent`・`timeGetDevCaps`)。timeGetDevCaps は分解能の範囲 1..1000000 を書く (guest/timecaps.golden)。
//!
//! `timeGetTime` は実行を始めてからのミリ秒 (32 ビットで回る)。分解能は要求を数えるだけで、時計の
//! 進み方は変えない (sake の時計はいつもナノ秒)。`timeSetEvent` の時計は、Windows の winmm と同じく
//! プロセスに一つの時計のスレッド (初めて時計を作るときに作る) が、期限の早い順に手続きを呼ぶ。周期の
//! 時計は前の期限に周期を足した時刻を次の期限にする (手続きが遅れても期限は前へずれない)。手続きの
//! 呼び出しは一つずつで、手続きの中で作った・消した時計は次の期限から効く (guest/mmtimer.golden)。

use sake_save::Save;
use sake::win::args::{DataLength, Flags, Millis, Param, TimerNumber};
use crate::cases::WinmmCase;
use sake::win::abi::{self, Guest};
use sake_ordered::BTreeMap;
use std::num::NonZeroU32;

use kome::{Deadline, Duration, Instant, ObjectId, SignalOp, ThreadId};

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};

use super::needs::{self, Service};
use super::Winmm;
use super::api::RETRIES;

/// 成功 (TIMERR_NOERROR)。
const TIMERR_NOERROR: u32 = 0;
/// 範囲の外の分解能か、作れない時計 (TIMERR_NOCANDO)。
const TIMERR_NOCANDO: u32 = 97;
/// 分解能と期限の範囲 (ミリ秒、Windows の timeGetDevCaps の wPeriodMin・wPeriodMax)。
const PERIOD_MIN: u32 = 1;
const PERIOD_MAX: u32 = 1_000_000;
/// 一度だけの時計 (TIME_ONESHOT) と周期の時計 (TIME_PERIODIC)。
const TIME_PERIODIC: u32 = 1;

/// マルチメディアの時計の関数。
pub static APIS: [Api; 5] = [
    api!(Winmm, "timeBeginPeriod", time_begin_period),
    api!(Winmm, "timeEndPeriod", time_end_period),
    api!(Winmm, "timeSetEvent", time_set_event, loads Unmeasured),
    api!(Winmm, "timeKillEvent", time_kill_event),
    api!(Winmm, "timeGetDevCaps", time_get_dev_caps),
];

impl Timers {
    /// `thread` が時計のスレッドか。
    ///
    /// # 契約
    /// - 後: 時計のスレッドなら真 @test(sake::guests mmtimer::the_default_host_matches_windows)
    pub(super) fn serves(&self, thread: ThreadId) -> bool {
        self.service.is_some_and(|(service, _)| service == thread)
    }
}

/// 一つの時計。
#[derive(Clone, Copy, Debug, Save)]
struct Event {
    /// 次の期限。
    #[save(1)]
    due: Instant,
    /// 周期 (一度だけなら `None`)。
    #[save(2)]
    period: Option<Duration>,
    /// 手続き (LPTIMECALLBACK)。
    #[save(3)]
    callback: u32,
    /// 手続きへ渡す値。
    #[save(4)]
    user: u32,
}

/// プロセスのマルチメディアの時計。
#[derive(Debug, Default, Save)]
pub struct Timers {
    /// 時計の番号から時計へ。
    #[save(1)]
    events: BTreeMap<u32, Event>,
    /// 最後に作った時計の番号。
    #[save(2)]
    last: u32,
    /// 時計のスレッドと、それを起こす資源。
    #[save(3)]
    service: Option<(ThreadId, ObjectId)>,
}

/// TIMECAPS の大きさ (wPeriodMin・wPeriodMax)。
const TIMECAPS_LEN: u32 = 8;

/// 時計の能力 (分解能の範囲) を書く。
///
/// # 契約
/// - 拒む: 書けない (NULL でない) 入れ物は `Unsupported`
/// - 後: 大きさが TIMECAPS (8) 以上なら最初の 8 バイトに 1 と 1000000 を書いて TIMERR_NOERROR。小さいか NULL の入れ物は何も書かずに TIMERR_NOCANDO。最後のエラーは変えない @test(sake::guests timecaps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, DataLength)) -> Result<Reply, End>)]
fn time_get_dev_caps(ctx: &mut Ctx<'_, '_, Winmm>, (caps, size): (Va, DataLength)) -> Result<Reply, End> {
    if caps.get() == 0 || size.0 < TIMECAPS_LEN {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    }
    let bytes: Vec<u8> = sake::guest::le_bytes(&[PERIOD_MIN, PERIOD_MAX]);
    let (_, core, env) = ctx.parts();
    if abi::write_bytes(core.process, env, caps, &bytes).or_fault()?.is_err() {
        return Err(unsupported("timeGetDevCaps", WinmmCase::UnwritableBuffer));
    }
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 要求できる分解能 (1 から 1000000 ミリ秒) なら、その 0 でない数。
///
/// # 契約
/// - 拒む: なし
/// - 後: 範囲の中なら `Some`、外なら `None` @test(sake::guests mmtimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 分解能はどの値でも (範囲を確かめるだけ)
fn requested_period(period: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(period).filter(|period| (PERIOD_MIN..=PERIOD_MAX).contains(&period.get()))
}

/// 分解能を要求する。
///
/// # 契約
/// - 拒む: 同じ分解能を 2^32 回要求すれば `Unsupported`
/// - 後: 1 から 1000000 なら要求を数えて TIMERR_NOERROR、範囲の外は TIMERR_NOCANDO @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を数えた後で、周期のタイマを予約し直す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Millis,)) -> Result<Reply, End>)]
fn time_begin_period(ctx: &mut Ctx<'_, '_, Winmm>, (period,): (Millis,)) -> Result<Reply, End> {
    let Some(period) = requested_period(period.0) else {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    };
    let (_, core, env) = ctx.parts();
    core.request_period(env.kernel, period)?.ok_or(unsupported("timeBeginPeriod", WinmmCase::ResolutionOverflow))?;
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 分解能の要求を一つ取り消す。
///
/// # 契約
/// - 拒む: 周期のタイマを予約し直せなければ `End`
/// - 後: 同じ分解能の要求が残っていれば一つ減らして TIMERR_NOERROR、無ければ TIMERR_NOCANDO @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を減らした後で、周期のタイマを予約し直す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Millis,)) -> Result<Reply, End>)]
fn time_end_period(ctx: &mut Ctx<'_, '_, Winmm>, (period,): (Millis,)) -> Result<Reply, End> {
    let Some(period) = requested_period(period.0) else {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    };
    let (_, core, env) = ctx.parts();
    let result = match core.withdraw_period(env.kernel, period)? {
        Some(()) => TIMERR_NOERROR,
        None => TIMERR_NOCANDO,
    };
    Ok(Reply::Return(result))
}

/// 時計を作る。
///
/// # 契約
/// - 拒む: TIME_CALLBACK_EVENT_SET・TIME_CALLBACK_EVENT_PULSE と TIME_KILL_SYNCHRONOUS は止める
/// - 後: 期限 `delay` (1 から 1000000 ミリ秒) の後に時計のスレッドが手続きを呼ぶ時計の番号 (0 でない)。範囲の外の期限は 0 (分解能は見ない) @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 時計のスレッドを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Millis, Millis, Va, Param, Flags)) -> Result<Reply, End>)]
fn time_set_event(ctx: &mut Ctx<'_, '_, Winmm>, (delay, _resolution, callback, user, flags): (Millis, Millis, Va, Param, Flags)) -> Result<Reply, End> {
    const API: &str = "timeSetEvent";
    if flags.0 & !TIME_PERIODIC != 0 {
        return Err(unsupported(API, WinmmCase::TimeEventCallback));
    }
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&delay.0) {
        return Ok(Reply::Return(0));
    }
    let span = Duration::from_nanos(u64::from(delay.0).saturating_mul(1_000_000));
    let due = ctx.now().checked_add(span).ok_or(state("時計の期限"))?;
    let period = (flags.0 & TIME_PERIODIC != 0).then_some(span);
    let id = ctx.dll().timers.last.checked_add(1).ok_or(unsupported(API, WinmmCase::ClockOverflow))?;
    let wake = match ctx.dll().timers.service {
        Some((_, wake)) => wake,
        None => start_service(ctx)?,
    };
    let (winmm, core, env) = ctx.parts();
    winmm.timers.last = id;
    winmm.timers.events.insert(id, Event { due, period, callback: callback.get(), user: user.0 });
    env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(id))
}

/// 時計のスレッドを作る。
///
/// # 契約
/// - 前: 時計のスレッドはまだ無い @caller
/// - 拒む: 資源を作れなければ `Limit`
/// - 後: 時計のスレッドとそれを起こす資源を覚え、資源を返す @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
fn start_service(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<ObjectId, End> {
    let (thread, wake) = needs::spawn_service(ctx, Service::Timer, 0)?;
    ctx.dll_mut().timers.service = Some((thread, wake));
    Ok(wake)
}

/// 時計を消す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 時計 `id` があれば消して TIMERR_NOERROR、時計のスレッドを作った後の 0 は TIMERR_NOERROR、他は TIMERR_NOCANDO @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (TimerNumber,)) -> Result<Reply, End>)]
fn time_kill_event(ctx: &mut Ctx<'_, '_, Winmm>, (id,): (TimerNumber,)) -> Result<Reply, End> {
    let timers = &mut ctx.dll_mut().timers;
    // Windows 実機は、時計のスレッドを作った後の番号 0 に TIMERR_NOERROR を返す。
    let zero = id.0 == 0 && timers.service.is_some();
    Ok(Reply::Return(if timers.events.remove(&id.0).is_some() || zero { TIMERR_NOERROR } else { TIMERR_NOCANDO }))
}

/// 時計のスレッドの一回分: 期限の来た最も早い時計の手続きを呼び (周期なら次の期限を決め、一度だけなら
/// 消す)、無ければ次の期限か、時計が作られるまで待つ。文脈の位置は時計のスレッドの入口。
///
/// # 契約
/// - 前: 文脈のスレッドは時計のスレッド @caller
/// - 拒む: 時計のスレッドでなければ `state` の失敗
/// - 後: 手続きの呼び出しか待ち @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを登録する途中で止まる
pub(super) fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let (winmm, _, env) = ctx.parts();
    let (owner, wake) = winmm.timers.service.ok_or(state("時計のスレッドが無い"))?;
    if owner != thread {
        return Err(state("時計のスレッドでないスレッドの時計の処理"));
    }
    for _ in 0..RETRIES {
        let now = env.kernel.now();
        let earliest = winmm.timers.events.iter().min_by_key(|(id, event)| (event.due, **id)).map(|(id, event)| (*id, *event));
        if let Some((id, event)) = earliest
            && event.due <= now
        {
            match event.period {
                Some(period) => {
                    let next = event.due.checked_add(period).ok_or(state("時計の次の期限"))?;
                    if let Some(entry) = winmm.timers.events.get_mut(&id) {
                        entry.due = next;
                    }
                }
                None => {
                    winmm.timers.events.remove(&id);
                }
            }
            let args = [id, 0, event.user, 0, 0].map(Arg::Value).to_vec();
            return Ok(Reply::Call(Callback { target: event.callback, args, then: Then::Service }));
        }
        let deadline = match earliest {
            Some((_, event)) => Deadline::At(event.due),
            None => Deadline::Never,
        };
        if let Some(blocked) = needs::sleep(env, thread, wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("時計のスレッドの待ちが何も無いのに解け続けた"))
}
