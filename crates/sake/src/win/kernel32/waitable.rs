//! 待機可能タイマ (kernel32 の `CreateWaitableTimerA`・`SetWaitableTimer`・`CancelWaitableTimer`)。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

use std::num::NonZeroU64;

use crate::win::cases::Kernel32Case;
use kome::{Instant, SignalMode, SignalOp, SignalSpec, TimerId};

use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::Reply;
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cycles::{Cycle, Pace};

/// 待機可能タイマの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "CreateWaitableTimerA", create_waitable_timer_a),
    api!(Kernel32, "SetWaitableTimer", set_waitable_timer),
    api!(Kernel32, "CancelWaitableTimer", cancel_waitable_timer),
];

/// 待機可能タイマ: 待つ合図と、それへ通知する kome のタイマ。名前の無いタイマだけを作るので、ハンドルは
/// いつも一つで、閉じるとタイマと合図の両方を放す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitableTimer {
    /// 待つ合図 (このハンドルの分を保持している)。
    pub(in crate::win) object: kome::ObjectId,
    /// 合図へ通知する kome のタイマ。
    pub(in crate::win) timer: TimerId,
}

/// 100 ナノ秒 (FILETIME と期限の単位) のナノ秒。
const UNIT_NANOS: u64 = 100;

/// 1 ミリ秒 (周期の単位) のナノ秒。
const NANOS_PER_MILLI: u64 = 1_000_000;

/// 周期が負だった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Negative;

/// 期限 `due` (100 ナノ秒単位。負なら今からの相対、0 以上なら 1601 年からの UTC の絶対) を、今の仮想時刻
/// `now` と壁時計 `wall` (1601 年からの 100 ナノ秒) から仮想時刻にする。過ぎた絶対の期限は今。
///
/// # 契約
/// - 後: 負なら `now` に `-due` × 100 ナノ秒を足した時刻、0 以上なら `due - wall` (負なら 0) × 100 ナノ秒を足した時刻 (どちらも溢れれば最大の時刻) @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_due_nanos)
///
/// 篩型で絞らない: 期限と時刻はどの値でも (足して飽和するだけ)
#[flux_rs::spec(fn(Instant, u64, i64) -> Instant)]
const fn due_instant(now: Instant, wall: u64, due: i64) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(due_nanos(wall, due)))
}

/// 期限 `due` までのナノ秒 ([`due_instant`] の、今からの長さ)。
///
/// # 契約
/// - 後: 負なら `-due` × 100、0 以上なら `due - wall` (負なら 0) × 100 (溢れれば u64 の最大) @kani(waitable_due_nanos)
///
/// 篩型で絞らない: 期限と壁時計はどの値でも (引いて掛けて飽和するだけ)
#[flux_rs::sig(fn(u64, i64) -> u64)]
pub(super) const fn due_nanos(wall: u64, due: i64) -> u64 {
    let units = if due < 0 { due.unsigned_abs() } else { due.cast_unsigned().saturating_sub(wall) };
    units.saturating_mul(UNIT_NANOS)
}

/// CreateWaitableTimerA の `manual` から合図の種類: 0 でなければ手動 (待ちで減らない)、0 なら自動 (待ちが成立するたびに減る)。
///
/// # 契約
/// - 後: `manual` が 0 でなければ `Keep`、0 なら `Consume` @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_signal_mode)
///
/// 篩型で絞らない: BOOL はどの値でも (0 か、そうでないかだけを見る)
#[flux_rs::sig(fn(u32) -> SignalMode)]
const fn timer_signal_mode(manual: u32) -> SignalMode {
    if manual != 0 { SignalMode::Keep } else { SignalMode::Consume }
}

/// SetWaitableTimer の周期 `period` (符号つき 32 ビットのミリ秒) のナノ秒。0 なら一度だけ。
///
/// # 契約
/// - 拒む: 負なら `Err` (Windows 実機: guest/waitcycle.golden の negative)
/// - 後: 0 なら `None`、正ならそのミリ秒のナノ秒 @kani(waitable_periods)
///
/// 篩型で絞らない: 周期はどの値でも (符号を確かめて掛けるだけ)
#[flux_rs::sig(fn(u32) -> Result<Option<NonZeroU64>, Negative>)]
fn cycle_period(period: u32) -> Result<Option<NonZeroU64>, Negative> {
    if period.cast_signed() < 0 {
        return Err(Negative);
    }
    Ok(NonZeroU64::new(u64::from(period).saturating_mul(NANOS_PER_MILLI)))
}

/// CancelWaitableTimer の答え: タイマが動いていたか (`armed`) によらず TRUE (Windows 実機: guest/waittimer.golden の
/// cancel_armed・cancel_again)。
///
/// # 契約
/// - 後: いつも TRUE @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_cancel_reply)
///
/// 篩型で絞らない: 真偽はどちらでも (答えは同じ)
#[flux_rs::sig(fn(bool) -> u32)]
const fn cancel_reply(armed: bool) -> u32 {
    match armed {
        true | false => TRUE,
    }
}

/// # 契約
/// - 拒む: セキュリティ属性か名前の指定なら `Unsupported`。ハンドルが尽きれば (合図とタイマを放してから) `Limit`
/// - 後: 手動 (`manual` が 0 でない) か自動の、止まって合図の無いタイマを作ってハンドルを返し、最後のエラーを 0 にする @test(sake::guests waittimer::the_default_host_matches_windows)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図かタイマを作った後で止まれば、作ったものを放してから止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateWaitableTimerA";
    if security != 0 {
        return Err(unsupported(API, Kernel32Case::SecurityAttributesGiven));
    }
    if name != 0 {
        return Err(unsupported(API, Kernel32Case::WaitableTimerName));
    }
    let process = ctx.process();
    let Ok(object) = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(timer_signal_mode(manual), 1)))? else {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0);
    };
    let Ok(timer) = or_limit(ctx.env().kernel.create_timer(process, object))? else {
        ctx.env().kernel.release_object(process, object)?;
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0);
    };
    let Some(handle) = ctx.parts().1.handles.insert(Object::Timer(WaitableTimer { object, timer })) else {
        release(ctx, WaitableTimer { object, timer })?;
        return Err(End::Limit(kome::Resource::HostMemory));
    };
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// タイマ `timer` を放す (kome のタイマを壊し、合図の保持を放す)。CloseHandle と、作る途中で止まるときに使う。
///
/// # 契約
/// - 前: `timer` のハンドルは表に無い (消した後か、入れる前) @caller
/// - 拒む: kome の失敗なら `End`
/// - 後: kome のタイマが無くなり、合図の保持が一つ減る @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — タイマを壊した後で合図を放す途中で止まる
pub(in crate::win) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, timer: WaitableTimer) -> Result<(), End> {
    let process = ctx.process();
    ctx.parts().1.cycles.set(timer.timer, None);
    ctx.env().kernel.drop_timer(timer.timer)?;
    ctx.env().kernel.release_object(process, timer.object)?;
    Ok(())
}

/// ハンドル `handle` の待機可能タイマ (他のハンドルや無いハンドルは None)。
///
/// # 契約
/// - 拒む: 疑似ハンドルかレジストリのキーなら `Unsupported`
/// - 後: 待機可能タイマのハンドルならそのタイマ、他は None @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Option<WaitableTimer>, End>)]
fn timer_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Option<WaitableTimer>, End> {
    pseudo(api, handle)?;
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Timer(timer)) => Ok(Some(timer)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(None),
    }
}

/// # 契約
/// - 拒む: 完了の手続き、復帰の指定なら `Unsupported`。期限を読めなければアクセス違反の返事
/// - 後: 待機可能タイマなら合図を 0 に戻し、期限 ([`due_instant`]) 以後の最初の時計の割り込み ([`crate::win::winmm::timer::Periods::expiry`]) にタイマを合わせて (前の設定は外す)、周期が正ならその周期で繰り返し ([`crate::win::kernel32::cycles`]) @test(sake::guests waitcycle::the_default_host_matches_windows)、TRUE で、最後のエラーを 0 にする @test(sake::guests waittimer::the_default_host_matches_windows)。期限の列の席が取れなければ何も変えずに ERROR_NO_SYSTEM_RESOURCES で FALSE。負の周期なら (ハンドルより先に) ERROR_INVALID_PARAMETER、タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — タイマを合わせた後で合図を戻す途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, due, period, routine, _argument, resume): (u32, Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetWaitableTimer";
    if routine != 0 {
        return Err(unsupported(API, Kernel32Case::WaitableTimerRoutine));
    }
    if resume != 0 {
        return Err(unsupported(API, Kernel32Case::WaitableTimerResume));
    }
    let Ok(period) = cycle_period(period) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let Some(timer) = timer_of(ctx, API, handle)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let raw = match ctx.read_or_raise::<[u8; 8]>(due)? {
        Ok(raw) => i64::from_le_bytes(raw),
        Err(reply) => return Ok(reply),
    };
    let wall = ctx.env().host.wall().utc;
    let due = due_instant(ctx.now(), wall, raw);
    let expiry = ctx.core().periods.expiry(due);
    let process = ctx.process();
    if or_limit(ctx.env().kernel.arm_timer(timer.timer, expiry, None))?.is_err() {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    }
    let core = ctx.parts().1;
    let interval = core.periods.interval_nanos();
    core.cycles.set(timer.timer, period.map(|period| Cycle { process, object: timer.object, pace: Pace { due: due.nanos(), period, interval } }));
    ctx.env().kernel.signal(process, timer.object, SignalOp::Set(0))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 疑似ハンドルかレジストリのキーなら `Unsupported`
/// - 後: 待機可能タイマならタイマを (周期の繰り返しも) 止めて (合図はそのまま) TRUE。最後のエラーは変えない @test(sake::guests waittimer::the_default_host_matches_windows)。タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn cancel_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let Some(timer) = timer_of(ctx, "CancelWaitableTimer", handle)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    ctx.parts().1.cycles.set(timer.timer, None);
    let armed = ctx.env().kernel.disarm_timer(timer.timer)?;
    Ok(Reply::Return(cancel_reply(armed)))
}

#[cfg(kani)]
mod proofs;
