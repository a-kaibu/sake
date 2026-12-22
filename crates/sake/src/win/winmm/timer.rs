//! winmm のマルチメディアの時計 (`timeGetTime`・`timeBeginPeriod`・`timeEndPeriod`・`timeSetEvent`・
//! `timeKillEvent`・`timeGetDevCaps`)。timeGetDevCaps は分解能の範囲 1..1000000 を書く (guest/timecaps.golden)。
//!
//! `timeGetTime` は実行を始めてからのミリ秒 (32 ビットで回る)。分解能は要求を数えるだけで、時計の
//! 進み方は変えない (sake の時計はいつもナノ秒)。`timeSetEvent` の時計は、Windows の winmm と同じく
//! プロセスに一つの時計のスレッド (初めて時計を作るときに作る) が、期限の早い順に手続きを呼ぶ。周期の
//! 時計は前の期限に周期を足した時刻を次の期限にする (手続きが遅れても期限は前へずれない)。手続きの
//! 呼び出しは一つずつで、手続きの中で作った・消した時計は次の期限から効く (guest/mmtimer.golden)。

use crate::win::cases::WinmmCase;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroU64};

use kome::{Deadline, Duration, Instant, Interruptible, ObjectId, SignalOp, ThreadId, WaitMode, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::api::At;
use crate::win::{Env, GateTarget, Pending, Reply, Windows, state};

use super::needs::{self, Service};
use super::Winmm;

/// マルチメディアの時計の関数。
pub static APIS: [Api; 5] = [
    api!(Winmm, "timeBeginPeriod", time_begin_period),
    api!(Winmm, "timeEndPeriod", time_end_period),
    api!(Winmm, "timeSetEvent", time_set_event, loads Unmeasured),
    api!(Winmm, "timeKillEvent", time_kill_event),
    api!(Winmm, "timeGetDevCaps", time_get_dev_caps),
];

/// 成功 (TIMERR_NOERROR)。
const TIMERR_NOERROR: u32 = 0;
/// 範囲の外の分解能か、作れない時計 (TIMERR_NOCANDO)。
const TIMERR_NOCANDO: u32 = 97;
/// 分解能と期限の範囲 (ミリ秒、Windows の timeGetDevCaps の wPeriodMin・wPeriodMax)。
const PERIOD_MIN: u32 = 1;
const PERIOD_MAX: u32 = 1_000_000;
/// 一度だけの時計 (TIME_ONESHOT) と周期の時計 (TIME_PERIODIC)。
const TIME_PERIODIC: u32 = 1;
/// 待ちが期限より先に解けたとき、もう一度確かめる回数。
const RETRIES: u32 = 4;

/// 一つの時計。
#[derive(Clone, Copy, Debug)]
struct Event {
    /// 次の期限。
    due: Instant,
    /// 周期 (一度だけなら `None`)。
    period: Option<Duration>,
    /// 手続き (LPTIMECALLBACK)。
    callback: u32,
    /// 手続きへ渡す値。
    user: u32,
}

/// プロセスのマルチメディアの時計。
#[derive(Debug, Default)]
pub struct Timers {
    /// 時計の番号から時計へ。
    events: BTreeMap<u32, Event>,
    /// 最後に作った時計の番号。
    last: u32,
    /// 時計のスレッドと、それを起こす資源。
    service: Option<(ThreadId, ObjectId)>,
}

/// プロセスの時計の分解能の要求 (`timeBeginPeriod` の数から `timeEndPeriod` の数を引いた数、分解能ごと)。
/// 待ち (Sleep・WaitForSingleObject) が解ける時計の割り込みの間隔を決めるので、DLL に属さずプロセスの核に置く。
#[derive(Debug, Default)]
pub struct Periods(BTreeMap<NonZeroU32, u32>);

impl Periods {
    /// 待ちが解ける時計の割り込みの間隔のナノ秒。要求が無ければ既定の 15.625 ミリ秒、あれば最も細かい要求
    /// (15.625 ミリ秒より粗くはしない)。Windows 実機の timeBeginPeriod(1) の間、Sleep(n) は n + 1 ミリ秒で
    /// 解ける (guest/sleepgrid.golden の period1.*)。
    ///
    /// # 契約
    /// - 後: 要求の最小のミリ秒をナノ秒にした数と 15.625 ミリ秒の小さい方 (要求が無ければ 15.625 ミリ秒) @test(sake::guests sleepgrid::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 分解能はどの値でも (表の最初の鍵を写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Periods) -> NonZeroU64)]
    pub fn interval_nanos(&self) -> NonZeroU64 {
        self.0.keys().next().map_or(TICK, |millis| NonZeroU64::from(*millis).saturating_mul(MILLI).min(TICK))
    }

    /// 待ちを今 `now` から `millis` ミリ秒にしたときに解ける時刻: `now + millis` の後 (同じ時刻は含まない) の
    /// 最初の時計の割り込み。Windows 実機は割り込みの直後からの Sleep(1) で割り込み 1 つ、Sleep(15) で 1 つ、
    /// Sleep(16) で 2 つ、Sleep(31) で 2 つ、Sleep(32) で 3 つ待ち、timeBeginPeriod(1) の間は Sleep(n) で n + 1
    /// ミリ秒待つ (guest/sleepgrid.golden)。
    ///
    /// # 契約
    /// - 後: 位相を足した `now + millis` ミリ秒を割り込みの間隔で切り捨て、一つ進めた割り込みの時刻 @test(sake::guests sleepgrid::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻は 64 ビットの全ての値をとり、期限はその割り込みへの切り上げ
    #[must_use]
    #[flux_rs::spec(fn(&Periods, Instant, u32) -> Instant)]
    pub fn wake_after(&self, now: Instant, millis: u32) -> Instant {
        let interval = self.interval_nanos();
        let due = now.nanos().saturating_add(u64::from(millis).saturating_mul(1_000_000)).saturating_add(TICK_PHASE_NANOS);
        let next = (due / interval).saturating_add(1).saturating_mul(interval.get());
        Instant::from_nanos(next.saturating_sub(TICK_PHASE_NANOS))
    }

    /// 期限 `due` の待機可能タイマが通知する時刻: `due` 以後 (同じ時刻を含む) の最初の時計の割り込み
    /// (guest/waittimer.golden、808 の guest/waitgrid の測り)。
    ///
    /// # 契約
    /// - 後: 位相を足した `due` を割り込みの間隔で切り上げた割り込みの時刻 @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_expiry_on_the_grid)
    ///
    /// 篩型で絞らない: 時刻は 64 ビットの全ての値をとり、期限はその割り込みへの切り上げ
    #[must_use]
    #[flux_rs::spec(fn(&Periods, Instant) -> Instant)]
    pub fn expiry(&self, due: Instant) -> Instant {
        Instant::from_nanos(expiry_nanos(due.nanos(), self.interval_nanos()))
    }
}

/// 今 `now` までに過ぎた最後の割り込みの時刻 (まだ無ければ 0)。
///
/// # 契約
/// - 後: `now` 以前で、位相を足すと `interval` の倍数になる最大のナノ秒 (無ければ 0) @kani(cycle_passed_interrupt)
///
/// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
#[flux_rs::sig(fn(u64, NonZeroU64) -> u64)]
pub(in crate::win) const fn passed_nanos(now: u64, interval: NonZeroU64) -> u64 {
    (now.saturating_add(TICK_PHASE_NANOS) / interval.get()).saturating_mul(interval.get()).saturating_sub(TICK_PHASE_NANOS)
}

/// [`Periods::expiry`] の計算: 位相を足した `due` を `interval` で切り上げ、位相を戻したナノ秒。
///
/// # 契約
/// - 後: `due` 以上で、位相を足すと `interval` の倍数になる最小のナノ秒 (溢れれば飽和) @kani(waitable_expiry_on_the_grid)
///
/// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
#[flux_rs::sig(fn(u64, NonZeroU64) -> u64)]
pub(in crate::win) const fn expiry_nanos(due: u64, interval: NonZeroU64) -> u64 {
    due.saturating_add(TICK_PHASE_NANOS).div_ceil(interval.get()).saturating_mul(interval.get()).saturating_sub(TICK_PHASE_NANOS)
}

/// 実行を始めてからのミリ秒 (winmm の timeGetTime の値)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 時刻のミリ秒 (32 ビットで回る) @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 時刻は 64 ビットの全ての値をとる
#[flux_rs::spec(fn(Instant) -> u32)]
pub(in crate::win) const fn time_millis(now: Instant) -> u32 {
    let [b0, b1, b2, b3, ..] = (now.nanos() / 1_000_000).to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// GetTickCount が進む間隔 (時計の割り込み、15.625 ミリ秒) のナノ秒。Windows 実機の GetTickCount は
/// 起動からの割り込みの数 × 15.625 ミリ秒の切り捨てで、15 か 16 ずつ進み、timeBeginPeriod(1) の後も同じ (guest/tickcount.golden)。
pub(super) const TICK_NANOS: u64 = 15_625_000;

/// [`TICK_NANOS`] の 0 でない形 (割り込みの間隔で割るとき)。
const TICK: NonZeroU64 = match NonZeroU64::new(TICK_NANOS) {
    Some(tick) => tick,
    None => panic!("割り込みの間隔は 0 でない"),
};

/// 1 ミリ秒のナノ秒。
const MILLI: NonZeroU64 = match NonZeroU64::new(1_000_000) {
    Some(milli) => milli,
    None => panic!("1 ミリ秒は 0 でない"),
};
/// 割り込み 8 回分のミリ秒 (15.625 × 8)。
pub(super) const EIGHT_TICKS_MILLIS: u64 = 125;
/// GetTickCount の格子を timeGetTime の時計より進める量のナノ秒。Windows 実機の二つの時計の位相は起動ごとに違い、
/// GetTickCount が timeGetTime より大きいことも、17 以上小さいことが無いことも測った (guest/tickcount.golden の far)。
/// 実機でも位相によって切り捨ての差が 16 になる起動がまれにある (2026-12-21 の CI で一度)。sake は 1 ミリ秒進めた
/// 位相に決め、差を 15 以下にする。
pub(in crate::win) const TICK_PHASE_NANOS: u64 = 1_000_000;

/// GetTickCount と GetTickCount64 が共有する、割り込みの格子上のミリ秒。
///
/// # 契約
/// - 拒む: なし
/// - 後: 位相を足した単調時刻が通過した割り込み数に 15.625 ミリ秒を掛け、端数を切り捨てる
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Instant) -> u64)]
pub(in crate::win) const fn tick_count_millis(now: Instant) -> u64 {
    let ticks = now.nanos().saturating_add(TICK_PHASE_NANOS) / TICK_NANOS;
    ticks.wrapping_mul(EIGHT_TICKS_MILLIS) / 8
}

/// `at` 以後で最初の時計の割り込みの番号 (GetTickCount と同じ格子)。Windows 実機のタイマは期限の後の割り込みで
/// 出せる状態になり、同じ割り込みで出せる状態になったものは後に作ったものから出る (guest/timerorder.golden)。
///
/// 篩型で絞らない: 時刻は 64 ビットの全ての値をとり、番号はその切り上げ
///
/// # 契約
/// - 拒む: なし
/// - 後: 位相を足した `at` を割り込みの間隔で切り上げた番号 @test(sake::guests timerorder::the_default_host_matches_windows)
/// - 変える: なし
#[must_use]
#[flux_rs::sig(fn(Instant) -> u64)]
pub const fn interrupt_at_or_after(at: Instant) -> u64 {
    at.nanos().saturating_add(TICK_PHASE_NANOS).div_ceil(TICK_NANOS)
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
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, u32)) -> Result<Reply, End>)]
fn time_get_dev_caps(ctx: &mut Ctx<'_, '_, Winmm>, (caps, size): (Va, u32)) -> Result<Reply, End> {
    if caps.get() == 0 || size < TIMECAPS_LEN {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    }
    let bytes: Vec<u8> = crate::guest::le_bytes(&[PERIOD_MIN, PERIOD_MAX]);
    let (_, core, env) = ctx.parts();
    if abi::write_bytes(core.process, env, caps, &bytes).or_fault()?.is_err() {
        return Err(unsupported("timeGetDevCaps", WinmmCase::UnwritableBuffer));
    }
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 分解能 `period` の要求を一つ足した数。
///
/// # 契約
/// - 拒む: 足すと 2^32 になれば `None`
/// - 後: 今の要求の数 + 1 @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Periods, NonZeroU32) -> Option<u32>)]
fn requested_count(periods: &Periods, period: NonZeroU32) -> Option<u32> {
    periods.0.get(&period).copied().unwrap_or(0).checked_add(1)
}

/// 要求できる分解能 (1 から 1000000 ミリ秒) なら、その 0 でない数。
///
/// # 契約
/// - 拒む: なし
/// - 後: 範囲の中なら `Some`、外なら `None` @test(sake::guests mmtimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 分解能はどの値でも (範囲を確かめるだけ)
#[flux_rs::spec(fn(u32) -> Option<NonZeroU32>)]
fn requested_period(period: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(period).filter(|period| (PERIOD_MIN..=PERIOD_MAX).contains(&period.get()))
}

/// 分解能の要求が変わった後の間隔で、呼んだプロセスの周期の待機可能タイマの割り込みを予約し直す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 動いている周期のタイマは、次の名目の期限以後の、新しい間隔の最初の割り込みで合図を立てる @test(sake::guests waitcycle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 幾つか予約し直した後で止まる
fn regrid(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    core.cycles.regrid(env.kernel, core.process, &core.periods)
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
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn time_begin_period(ctx: &mut Ctx<'_, '_, Winmm>, (period,): (u32,)) -> Result<Reply, End> {
    let Some(period) = requested_period(period) else {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    };
    let count = requested_count(&ctx.core().periods, period).ok_or(unsupported("timeBeginPeriod", WinmmCase::ResolutionOverflow))?;
    ctx.parts().1.periods.0.insert(period, count);
    regrid(ctx)?;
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
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn time_end_period(ctx: &mut Ctx<'_, '_, Winmm>, (period,): (u32,)) -> Result<Reply, End> {
    let Some(period) = requested_period(period) else {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    };
    let periods = &mut ctx.parts().1.periods.0;
    match periods.get_mut(&period) {
        Some(count) if *count > 1 => *count = count.saturating_sub(1),
        Some(_) => {
            periods.remove(&period);
        }
        None => return Ok(Reply::Return(TIMERR_NOCANDO)),
    }
    regrid(ctx)?;
    Ok(Reply::Return(TIMERR_NOERROR))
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
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn time_set_event(ctx: &mut Ctx<'_, '_, Winmm>, (delay, _resolution, callback, user, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "timeSetEvent";
    if flags & !TIME_PERIODIC != 0 {
        return Err(unsupported(API, WinmmCase::TimeEventCallback));
    }
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&delay) {
        return Ok(Reply::Return(0));
    }
    let span = Duration::from_nanos(u64::from(delay).saturating_mul(1_000_000));
    let due = ctx.now().checked_add(span).ok_or(state("時計の期限"))?;
    let period = (flags & TIME_PERIODIC != 0).then_some(span);
    let id = ctx.dll().timers.last.checked_add(1).ok_or(unsupported(API, WinmmCase::ClockOverflow))?;
    let wake = match ctx.dll().timers.service {
        Some((_, wake)) => wake,
        None => start_service(ctx)?,
    };
    let (winmm, core, env) = ctx.parts();
    winmm.timers.last = id;
    winmm.timers.events.insert(id, Event { due, period, callback, user });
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
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn time_kill_event(ctx: &mut Ctx<'_, '_, Winmm>, (id,): (u32,)) -> Result<Reply, End> {
    let timers = &mut ctx.dll_mut().timers;
    // Windows 実機は、時計のスレッドを作った後の番号 0 に TIMERR_NOERROR を返す。
    let zero = id == 0 && timers.service.is_some();
    Ok(Reply::Return(if timers.events.remove(&id).is_some() || zero { TIMERR_NOERROR } else { TIMERR_NOCANDO }))
}

/// 時計のスレッドの一回分: 期限の来た最も早い時計の手続きを呼び (周期なら次の期限を決め、一度だけなら
/// 消す)、無ければ次の期限か、時計が作られるまで待つ。
///
/// # 契約
/// - 前: `thread` は時計のスレッド @caller
/// - 拒む: 時計のスレッドでなければ `state` の失敗
/// - 後: 手続きの呼び出しか待ち @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 待ちを登録する途中で止まる
pub(crate) fn service(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    let eip = win.gate_address(GateTarget::TimerService).ok_or(state("時計のスレッドの入口が無い"))?;
    serve(&mut Ctx::new(win, env, At { thread, eip }))
}

/// [`service`] の本体。文脈の位置は時計のスレッドの入口。
///
/// # 契約
/// - 前: 文脈のスレッドは時計のスレッド @caller
/// - 拒む: 時計のスレッドでなければ `state` の失敗
/// - 後: 手続きの呼び出しか待ち @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを登録する途中で止まる
fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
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
            return Ok(Reply::Call(Callback { target: event.callback, args, then: Then::Timer }));
        }
        let deadline = earliest.map_or(Deadline::Never, |(_, event)| Deadline::At(event.due));
        match or_limit(env.kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Timer)),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("時計のスレッドの待ちが何も無いのに解け続けた"))
}
