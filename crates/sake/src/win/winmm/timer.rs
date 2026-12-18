//! winmm のマルチメディアの時計 (`timeGetTime`・`timeBeginPeriod`・`timeEndPeriod`・`timeSetEvent`・
//! `timeKillEvent`・`timeGetDevCaps`)。timeGetDevCaps は分解能の範囲 1..1000000 を書く (guest/timecaps.golden)。
//!
//! `timeGetTime` は実行を始めてからのミリ秒 (32 ビットで回る)。分解能は要求を数えるだけで、時計の
//! 進み方は変えない (sake の時計はいつもナノ秒)。`timeSetEvent` の時計は、Windows の winmm と同じく
//! プロセスに一つの時計のスレッド (初めて時計を作るときに作る) が、期限の早い順に手続きを呼ぶ。周期の
//! 時計は前の期限に周期を足した時刻を次の期限にする (手続きが遅れても期限は前へずれない)。手続きの
//! 呼び出しは一つずつで、手続きの中で作った・消した時計は次の期限から効く (guest/mmtimer.golden)。

use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use kome::{Deadline, Duration, Instant, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::calls::return_words_64;
use crate::win::user32::millis;
use crate::win::{Env, GateTarget, Pending, Reply, Windows, state};

/// マルチメディアの時計の関数。
pub static APIS: [Api; 8] = [
    api!("winmm", "timeGetTime", time_get_time),
    api!("kernel32", "GetTickCount", get_tick_count),
    api!("kernel32", "GetTickCount64", get_tick_count64),
    api!("winmm", "timeBeginPeriod", time_begin_period),
    api!("winmm", "timeEndPeriod", time_end_period),
    api!("winmm", "timeSetEvent", time_set_event),
    api!("winmm", "timeKillEvent", time_kill_event),
    api!("winmm", "timeGetDevCaps", time_get_dev_caps),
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
/// 時計のスレッドのスタックの大きさ。
const SERVICE_STACK: u32 = 0x1_0000;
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
    /// `timeBeginPeriod` の数から `timeEndPeriod` の数を引いた数 (分解能ごと)。
    periods: BTreeMap<u32, u32>,
}

/// 実行を始めてからのミリ秒 (winmm の timeGetTime と kernel32 の GetTickCount)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: kome の時刻のミリ秒 (32 ビットで回る。最後のエラーは変えない) @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: なし
fn time_get_time(_: &mut Windows, env: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(millis(env.kernel.now())))
}

/// GetTickCount が進む間隔 (時計の割り込み、15.625 ミリ秒) のナノ秒。Windows 実機の GetTickCount は
/// 起動からの割り込みの数 × 15.625 ミリ秒の切り捨てで、15 か 16 ずつ進み、timeBeginPeriod(1) の後も同じ (guest/tickcount.golden)。
pub(super) const TICK_NANOS: u64 = 15_625_000;
/// 割り込み 8 回分のミリ秒 (15.625 × 8)。
pub(super) const EIGHT_TICKS_MILLIS: u64 = 125;
/// GetTickCount の格子を timeGetTime の時計より進める量のナノ秒。Windows 実機の二つの時計の位相は起動ごとに違い、
/// GetTickCount が timeGetTime より大きいことも、16 以上小さいことが無いことも測った (guest/tickcount.golden の far)。
/// 位相 0 では切り捨てで差が 16 になりうるので、1 ミリ秒進めてその測った性質を保つ。
pub(super) const TICK_PHASE_NANOS: u64 = 1_000_000;

/// 起動からのミリ秒を、時計の割り込みの格子で数える。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: kome の時刻に 1 ミリ秒の位相を足した時刻までの割り込みの数 × 15.625 の切り捨て (32 ビットで回る)。timeGetTime より 16 以上小さくならない。最後のエラーは変えない @test(sake::tickcount tickcount::the_default_host_matches_windows)
/// - 変える: なし
fn get_tick_count(_: &mut Windows, env: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    let (low, _) = return_words_64(tick_count_millis(env.kernel.now()));
    Ok(Reply::Return(low))
}

/// 同じ単調時計を 64 ビットで数える。32 ビットの境界では回らず、最後のエラーは変えない。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 同じ時計のミリ秒を 64 ビットで返し、最後のエラーを変えない @test(sake::tickcount64 native_clock_invariants_match_windows)
/// - 変える: なし
fn get_tick_count64(_: &mut Windows, env: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return64(tick_count_millis(env.kernel.now())))
}

/// GetTickCount と GetTickCount64 が共有する、割り込みの格子上のミリ秒。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 位相を足した単調時刻が通過した割り込み数に 15.625 ミリ秒を掛け、端数を切り捨てる
/// - 変える: なし
pub(super) fn tick_count_millis(now: Instant) -> u64 {
    let ticks = now.nanos().saturating_add(TICK_PHASE_NANOS) / TICK_NANOS;
    ticks.wrapping_mul(EIGHT_TICKS_MILLIS) / 8
}

/// TIMECAPS の大きさ (wPeriodMin・wPeriodMax)。
const TIMECAPS_LEN: u32 = 8;

/// 時計の能力 (分解能の範囲) を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない (NULL でない) 入れ物は `Unsupported`
/// - 後: 大きさが TIMECAPS (8) 以上なら最初の 8 バイトに 1 と 1000000 を書いて TIMERR_NOERROR。小さいか NULL の入れ物は何も書かずに TIMERR_NOCANDO。最後のエラーは変えない @test(sake::timecaps timecaps::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn time_get_dev_caps(win: &mut Windows, env: &mut Env<'_>, _: At, [caps, size]: [u32; 2]) -> Result<Reply, End> {
    if caps == 0 || size < TIMECAPS_LEN {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    }
    let bytes: Vec<u8> = [PERIOD_MIN, PERIOD_MAX].iter().flat_map(|word| word.to_le_bytes()).collect();
    if abi::write_bytes(win.process, env, Va::new(caps), &bytes).or_fault()?.is_err() {
        return Err(unsupported("timeGetDevCaps", "書けない入れ物"));
    }
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 分解能を要求する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 同じ分解能を 2^32 回要求すれば `Unsupported`
/// - 後: 1 から 1000000 なら要求を数えて TIMERR_NOERROR、範囲の外は TIMERR_NOCANDO @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn time_begin_period(win: &mut Windows, _: &mut Env<'_>, _: At, [period]: [u32; 1]) -> Result<Reply, End> {
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&period) {
        return Ok(Reply::Return(TIMERR_NOCANDO));
    }
    let count = win.winmm.timers.periods.get(&period).copied().unwrap_or(0).checked_add(1).ok_or(unsupported("timeBeginPeriod", "同じ分解能を 2^32 回要求する"))?;
    win.winmm.timers.periods.insert(period, count);
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 分解能の要求を一つ取り消す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 同じ分解能の要求が残っていれば一つ減らして TIMERR_NOERROR、無ければ TIMERR_NOCANDO @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn time_end_period(win: &mut Windows, _: &mut Env<'_>, _: At, [period]: [u32; 1]) -> Result<Reply, End> {
    let periods = &mut win.winmm.timers.periods;
    match periods.get_mut(&period) {
        Some(count) if *count > 1 => *count = count.saturating_sub(1),
        Some(_) => {
            periods.remove(&period);
        }
        None => return Ok(Reply::Return(TIMERR_NOCANDO)),
    }
    Ok(Reply::Return(TIMERR_NOERROR))
}

/// 時計を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: TIME_CALLBACK_EVENT_SET・TIME_CALLBACK_EVENT_PULSE と TIME_KILL_SYNCHRONOUS は止める
/// - 後: 期限 `delay` (1 から 1000000 ミリ秒) の後に時計のスレッドが手続きを呼ぶ時計の番号 (0 でない)。範囲の外の期限は 0 (分解能は見ない) @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 時計のスレッドを作る途中で止まる
fn time_set_event(win: &mut Windows, env: &mut Env<'_>, _: At, [delay, _resolution, callback, user, flags]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "timeSetEvent";
    if flags & !TIME_PERIODIC != 0 {
        return Err(unsupported(API, "TIME_CALLBACK_EVENT_SET・TIME_CALLBACK_EVENT_PULSE・TIME_KILL_SYNCHRONOUS"));
    }
    if !(PERIOD_MIN..=PERIOD_MAX).contains(&delay) {
        return Ok(Reply::Return(0));
    }
    let span = Duration::from_nanos(u64::from(delay).saturating_mul(1_000_000));
    let due = env.kernel.now().checked_add(span).ok_or(state("時計の期限"))?;
    let period = (flags & TIME_PERIODIC != 0).then_some(span);
    let id = win.winmm.timers.last.checked_add(1).ok_or(unsupported(API, "2^32 個の時計"))?;
    let wake = match win.winmm.timers.service {
        Some((_, wake)) => wake,
        None => start_service(win, env)?,
    };
    win.winmm.timers.last = id;
    win.winmm.timers.events.insert(id, Event { due, period, callback, user });
    env.kernel.signal(win.process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(id))
}

/// 時計のスレッドを作る。
///
/// # 契約
/// - 前: 時計のスレッドはまだ無い @caller
/// - 拒む: 資源を作れなければ `Limit`
/// - 後: 時計のスレッドとそれを起こす資源を覚え、資源を返す @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — スレッドを作る途中で止まる
fn start_service(win: &mut Windows, env: &mut Env<'_>) -> Result<ObjectId, End> {
    let wake = or_limit(env.kernel.create_object(win.process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    let gate = win.gate_address(GateTarget::TimerService).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?;
    let id = win.spawn(env, Va::new(gate), 0, SERVICE_STACK, crate::win::TlsReason::ThreadAttach, kome::Start::Ready)?.map_err(End::Limit)?;
    let thread = win.records.thread(id).ok_or(state("時計のスレッドが無い"))?;
    win.winmm.timers.service = Some((thread, wake));
    Ok(wake)
}

/// 時計を消す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 時計 `id` があれば消して TIMERR_NOERROR、時計のスレッドを作った後の 0 は TIMERR_NOERROR、他は TIMERR_NOCANDO @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn time_kill_event(win: &mut Windows, _: &mut Env<'_>, _: At, [id]: [u32; 1]) -> Result<Reply, End> {
    // Windows 実機は、時計のスレッドを作った後の番号 0 に TIMERR_NOERROR を返す。
    let zero = id == 0 && win.winmm.timers.service.is_some();
    Ok(Reply::Return(if win.winmm.timers.events.remove(&id).is_some() || zero { TIMERR_NOERROR } else { TIMERR_NOCANDO }))
}

/// 時計のスレッドの一回分: 期限の来た最も早い時計の手続きを呼び (周期なら次の期限を決め、一度だけなら
/// 消す)、無ければ次の期限か、時計が作られるまで待つ。
///
/// # 契約
/// - 前: `thread` は時計のスレッド @caller
/// - 拒む: 時計のスレッドでなければ `state` の失敗
/// - 後: 手続きの呼び出しか待ち @test(sake::mmtimer mmtimer::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 待ちを登録する途中で止まる
pub(crate) fn service(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    let (owner, wake) = win.winmm.timers.service.ok_or(state("時計のスレッドが無い"))?;
    if owner != thread {
        return Err(state("時計のスレッドでないスレッドの時計の処理"));
    }
    for _ in 0..RETRIES {
        let now = env.kernel.now();
        let earliest = win.winmm.timers.events.iter().min_by_key(|(id, event)| (event.due, **id)).map(|(id, event)| (*id, *event));
        if let Some((id, event)) = earliest
            && event.due <= now
        {
            match event.period {
                Some(period) => {
                    let next = event.due.checked_add(period).ok_or(state("時計の次の期限"))?;
                    if let Some(entry) = win.winmm.timers.events.get_mut(&id) {
                        entry.due = next;
                    }
                }
                None => {
                    win.winmm.timers.events.remove(&id);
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
