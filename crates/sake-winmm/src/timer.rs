//! winmm のマルチメディアの時計 (`timeGetTime`・`timeBeginPeriod`・`timeEndPeriod`・`timeSetEvent`・
//! `timeKillEvent`・`timeGetDevCaps`)。timeGetDevCaps は分解能の範囲 1..1000000 を書く (guest/timecaps.golden)。
//!
//! `timeGetTime` は実行を始めてからのミリ秒 (32 ビットで回る)。分解能は要求を数えるだけで、時計の
//! 進み方は変えない (sake の時計はいつもナノ秒)。`timeSetEvent` の時計は、Windows の winmm と同じく
//! プロセスに一つの時計のスレッド (初めて時計を作るときに作る) が、期限の早い順に鳴らす。周期の
//! 時計は前の期限に周期を足した時刻を次の期限にする (手続きが遅れても期限は前へずれない)。手続きの
//! 呼び出しは一つずつで、手続きの中で作った・消した時計は次の期限から効く (guest/mmtimer.golden)。
//! timeSetEvent と timeKillEvent の処理は `sake_winmm_core::timer`。

use kome::{Deadline, SignalMode, SignalSpec};

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::api::{Api, Widths, api, unsupported};
use sake::win::args::{DataLength, Millis};
use sake::win::abi::{self, Guest};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::step::{self, Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_save::Save;
use sake_winmm_core::timer::calls::{Killing, Setting, Spawn, TIMERR_NOCANDO, TIMERR_NOERROR, TimeKillEvent, TimeSetEvent};
use sake_winmm_core::timer::{PERIOD_MAX, PERIOD_MIN, Service as Served, Turn, World};
use std::num::NonZeroU32;

use crate::cases::WinmmCase;

use super::api::RETRIES;
use super::needs::{self, Service};
use super::Winmm;

/// マルチメディアの時計の関数。
pub static APIS: [Api; 5] = [
    api!(Winmm, "timeBeginPeriod", time_begin_period),
    api!(Winmm, "timeEndPeriod", time_end_period),
    Api { widths: Widths::Narrow, classes: Vec::new, ..api!(Winmm, "timeSetEvent", step(setting) TimeSetEvent, loads Unmeasured) },
    Api { widths: Widths::Narrow, classes: Vec::new, ..api!(Winmm, "timeKillEvent", step(killing) TimeKillEvent) },
    api!(Winmm, "timeGetDevCaps", time_get_dev_caps),
];

/// timeSetEvent の借りる状態。
fn setting<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Setting<'a> {
    let (now, process) = (ctx.now(), ctx.process());
    let (winmm, _, env) = ctx.parts();
    Setting { timers: &mut winmm.timers, signals: env, process, now }
}

/// timeKillEvent の借りる状態。
fn killing<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Killing<'a> {
    let thread = ctx.thread();
    Killing { timers: &mut ctx.dll_mut().timers, thread }
}

impl Carry<Winmm> for Spawn {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Served, N>, End> {
        let (thread, wake) = needs::spawn_service(ctx, Service::Timer, 0)?;
        let (_, core, env) = ctx.parts();
        let idle = or_limit(env.kernel.create_object(core.process, SignalSpec::new(SignalMode::Keep, 1).starting_at(1)))?.map_err(End::Limit)?;
        Ok(Carried::Now(Served { thread, wake, idle }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Served, End> {
        Err(state("時計のスレッドはその場で作る"))
    }
}

/// TIMECAPS の大きさ (wPeriodMin・wPeriodMax)。
const TIMECAPS_LEN: u32 = 8;

/// 時計の能力 (分解能の範囲) を書く。
///
/// # 契約
/// - 拒む: 書けない (NULL でない) 入れ物は `Unsupported`
/// - 後: 大きさが TIMECAPS (8) 以上なら最初の 8 バイトに 1 と 1000000 を書いて TIMERR_NOERROR。小さいか NULL の入れ物は何も書かずに TIMERR_NOCANDO。最後のエラーは変えない @test(sake::guests timecaps::the_default_host_matches_windows)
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
/// - 後: 範囲の中なら `Some`、外なら `None` @test(sake::guests mmtimer::the_default_host_matches_windows)
fn requested_period(period: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(period).filter(|period| (PERIOD_MIN..=PERIOD_MAX).contains(&period.get()))
}

/// 分解能を要求する。
///
/// # 契約
/// - 拒む: 同じ分解能を 2^32 回要求すれば `Unsupported`
/// - 後: 1 から 1000000 なら要求を数えて TIMERR_NOERROR、範囲の外は TIMERR_NOCANDO @test(sake::guests mmtimer::the_default_host_matches_windows)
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

/// 時計のスレッドの一回分 ([`sake_winmm_core::timer::Timers::turn`]) の手続きを呼ぶか、眠る。文脈の位置は
/// 時計のスレッドの入口。
///
/// # 契約
/// - 前: 文脈のスレッドは時計のスレッド @caller
/// - 拒む: 時計のスレッドでなければ `state` の失敗
/// - 後: 手続きの呼び出しか待ち @test(sake::guests mmtimer::the_default_host_matches_windows)
pub(super) fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let service = ctx.dll().timers.service().ok_or(state("時計のスレッドが無い"))?;
    if service.thread != thread {
        return Err(state("時計のスレッドでないスレッドの時計の処理"));
    }
    for _ in 0..RETRIES {
        let at = ctx.at();
        let (winmm, core, env) = ctx.parts();
        let now = env.kernel.now();
        let turn = winmm.timers.turn(World { handles: &core.handles, signals: &mut *env, process: core.process }, now);
        let deadline: Deadline = match turn {
            Ok(Turn::Call { callback, id, user }) => {
                let args = [id, 0, user, 0, 0].map(Arg::Value).to_vec();
                return Ok(Reply::Call(Callback { target: callback, args, then: Then::Service }));
            }
            Ok(Turn::Sleep(deadline)) => deadline,
            Err(halt) => return step::halted("timeSetEvent", at, halt),
        };
        if let Some(blocked) = needs::sleep(env, thread, service.wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("時計のスレッドの待ちが何も無いのに解け続けた"))
}
