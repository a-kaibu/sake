//! 待機可能タイマ (kernel32 の `CreateWaitableTimer*`・`OpenWaitableTimer*`・`SetWaitableTimer`・`CancelWaitableTimer`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

use sake_save::Save;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

use kome::{Instant, Kernel, ObjectId, ProcessId, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, TimerId};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::args::{AccessMask, Ansi, Bool32, Flags, Millis, Param, Period, TextIn, Wide};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::fault::access_violation;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cycles::{Cycle, Cycles, Grid, Pace};
use crate::win::kernel32::mapping::SectionRights;
use crate::win::kernel32::named::{self, Recipe, mode};
use crate::win::kernel32::pipe;
use crate::win::kernel32::rights::Kind;
use crate::win::ticks::expiry_nanos;
use crate::win::{Reply, state};

/// 待機可能タイマの関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateWaitableTimerA", create_waitable_timer_a),
    api!(Kernel32, "CreateWaitableTimerW", create_waitable_timer_w),
    api!(Kernel32, "CreateWaitableTimerExA", create_waitable_timer_ex_a),
    api!(Kernel32, "CreateWaitableTimerExW", create_waitable_timer_ex_w),
    api!(Kernel32, "OpenWaitableTimerA", open_waitable_timer_a),
    api!(Kernel32, "OpenWaitableTimerW", open_waitable_timer_w),
    api!(Kernel32, "SetWaitableTimer", set_waitable_timer),
    api!(Kernel32, "SetWaitableTimerEx", set_waitable_timer_ex),
    api!(Kernel32, "CancelWaitableTimer", cancel_waitable_timer),
];

/// 待機可能タイマの状態。待つ合図 ([`crate::win::handles::Signal`]) で引く。
#[derive(Clone, Copy, Debug, Save)]
struct Waitable {
    /// 合図へ通知する kome のタイマ。
    #[save(1)]
    timer: TimerId,
    /// kome のタイマを作り、合図をタイマの分として一つ保持しているプロセス。終われば、ハンドルを持つ他のプロセスへ移す ([`owner_ended`])。
    #[save(2)]
    owner: ProcessId,
    /// SetWaitableTimer が合わせた、最初に通知する時刻 (合わせた時より後)。止めたか、一度も合わせていなければ `None`。
    #[save(3)]
    at: Option<Instant>,
    /// 期限を合わせる時計。
    #[save(4)]
    grid: Grid,
    /// 完了の手続き。
    #[save(5, absent = None)]
    routine: Option<Routine>,
}

/// 待機可能タイマの完了の手続き。
#[derive(Clone, Copy, Debug, Save)]
struct Routine {
    /// 設定したスレッド。手続きを呼ぶ。
    #[save(1)]
    thread: ThreadId,
    /// 手続きの番地。
    #[save(2)]
    target: Va,
    /// 渡す値。
    #[save(3)]
    argument: u32,
    /// 何度目の設定か ([`Waitables::sets`])。
    #[save(4)]
    set: u64,
    /// どこまで進んだか。
    #[save(5)]
    stage: Stage,
}

/// 完了の手続きの進み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 期限を待っている。
    #[save(1)]
    Armed,
    /// 積まれて、まだ呼ばれていない。この間に来た期限は積まない。
    #[save(2)]
    Queued,
    /// 一度だけの期限が来て、呼ばれた。
    #[save(3)]
    Done,
}

/// 完了の手続きを積んだタイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Rang {
    /// タイマの合図。
    #[save(1)]
    object: ObjectId,
    /// 何度目の設定で積んだか。
    #[save(2)]
    set: u64,
    /// 来た期限の時刻。
    #[save(3)]
    pub(super) at: Instant,
}

/// 期限が来て、完了の手続きを積むもの。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reached {
    /// 積むスレッド。
    pub(crate) thread: ThreadId,
    /// 手続きの番地。
    pub(super) routine: Va,
    /// 渡す値。
    pub(super) argument: u32,
    /// 積むタイマ。
    pub(super) rang: Rang,
}

/// システム全体の待機可能タイマ。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Waitables {
    #[save(1)]
    table: BTreeMap<ObjectId, Waitable>,
    /// 完了の手続きを設定した数。積まれた手続きが、止めたか設定し直したタイマのものかを見分ける。
    #[save(2, absent = 0)]
    sets: u64,
    /// 手続きを積んだまま最後のハンドルを閉じたタイマの設定の番号。積んだ手続きは閉じても呼ばれる (guest/timerapc.golden の
    /// mixed closed)。
    #[save(3, absent = BTreeSet::new())]
    orphans: BTreeSet<u64>,
}

/// 100 ナノ秒 (FILETIME と期限の単位) のナノ秒。
const UNIT_NANOS: u64 = 100;

/// 1 ミリ秒 (周期の単位) のナノ秒。
const NANOS_PER_MILLI: u64 = 1_000_000;

/// 理由の文字列の単位の数の上限 (UNICODE_STRING の長さは 16 ビットのバイト数)。
const LONGEST_REASON: usize = 0x7FFF;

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
const fn due_instant(now: Instant, wall: u64, due: i64) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(due_nanos(wall, due)))
}

/// 期限 `due` までのナノ秒 ([`due_instant`] の、今からの長さ)。
///
/// # 契約
/// - 後: 負なら `-due` × 100、0 以上なら `due - wall` (負なら 0) × 100 (溢れれば u64 の最大) @kani(waitable_due_nanos)
///
/// 篩型で絞らない: 期限と壁時計はどの値でも (引いて掛けて飽和するだけ)
pub(super) const fn due_nanos(wall: u64, due: i64) -> u64 {
    let units = if due < 0 { due.unsigned_abs() } else { due.cast_unsigned().saturating_sub(wall) };
    units.saturating_mul(UNIT_NANOS)
}

/// SetWaitableTimer の周期 `period` (符号つき 32 ビットのミリ秒) のナノ秒。0 なら一度だけ。
///
/// # 契約
/// - 拒む: 負なら `Err` (Windows 実機: guest/waitcycle.golden の negative)
/// - 後: 0 なら `None`、正ならそのミリ秒のナノ秒 @kani(waitable_periods)
///
/// 篩型で絞らない: 周期はどの値でも (符号を確かめて掛けるだけ)
fn cycle_period(period: Period) -> Result<Option<NonZeroU64>, Negative> {
    let millis = u64::try_from(period.0).map_err(|_| Negative)?;
    Ok(NonZeroU64::new(millis.saturating_mul(NANOS_PER_MILLI)))
}

/// CancelWaitableTimer の答え: タイマが動いていたか (`armed`) によらず TRUE (Windows 実機: guest/waittimer.golden の
/// cancel_armed・cancel_again)。
///
/// # 契約
/// - 後: いつも TRUE @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_cancel_reply)
///
/// 篩型で絞らない: 真偽はどちらでも (答えは同じ)
const fn cancel_reply(armed: bool) -> u32 {
    match armed {
        true | false => TRUE,
    }
}

/// 止まって合図の無いタイマを作る (呼び出したプロセスの、ハンドルの分とタイマの分の合図の保持を一つずつ持つ)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 待ちで `mode` に減る合図のタイマで、期限を `grid` に合わせる。kome の資源が尽きれば None (作りかけは放す) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作りかけを放してから止まる
pub(super) fn make(ctx: &mut Ctx<'_, '_, Kernel32>, mode: SignalMode, grid: Grid) -> Result<Option<ObjectId>, End> {
    let owner = ctx.process();
    let kernel = &mut *ctx.env().kernel;
    let Ok(object) = or_limit(kernel.create_object(owner, SignalSpec::new(mode, 1)))? else { return Ok(None) };
    let Some(timer) = attached(kernel, owner, object)? else {
        kernel.release_object(owner, object)?;
        return Ok(None);
    };
    ctx.dll_mut().waitables.table.insert(object, Waitable { timer, owner, at: None, grid, routine: None });
    Ok(Some(object))
}

/// `owner` の、合図 `object` へ通知する止まった kome のタイマを作り、合図をタイマの分として一つ保持する。
///
/// # 契約
/// - 前: `owner` は `object` を保持している @caller
/// - 拒む: kome の失敗なら `End`
/// - 後: 新しいタイマ。kome の資源が尽きれば None (何も残さない) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: kernel
/// - 失敗: 変えうる kernel — 作ったタイマを壊す途中で止まる
fn attached(kernel: &mut Kernel, owner: ProcessId, object: ObjectId) -> Result<Option<TimerId>, End> {
    let Ok(timer) = or_limit(kernel.create_timer(owner, object))? else { return Ok(None) };
    if or_limit(kernel.retain_object(owner, object))?.is_err() {
        kernel.drop_timer(timer)?;
        return Ok(None);
    }
    Ok(Some(timer))
}

impl Waitables {
    /// 最後のハンドルの閉じたタイマ `object` を消す (kome のタイマを壊し、タイマの分の合図の保持を放す。終わったプロセス `ended` のものは kome が
    /// 放し終えている)。
    ///
    /// # 契約
    /// - 前: `object` の最後のハンドルを閉じた @caller
    /// - 拒む: 状態が無ければ `state` の失敗、kome の失敗なら `End`
    /// - 後: タイマの状態も周期も無い @test(sake::guests waittimer::the_default_host_matches_windows)
    /// - 変える: self, cycles, kernel
    /// - 失敗: 変えうる self, cycles, kernel — 状態を消した後で止まる
    pub(in crate::win) fn forget(&mut self, cycles: &mut Cycles, kernel: &mut Kernel, object: ObjectId, ended: Option<ProcessId>) -> Result<(), End> {
        let waitable = self.table.remove(&object).ok_or(state("閉じる待機可能タイマの状態が無い"))?;
        cycles.take(waitable.timer);
        self.orphans.extend(waitable.routine.filter(|routine| routine.stage == Stage::Queued).map(|routine| routine.set));
        if ended != Some(waitable.owner) {
            kernel.drop_timer(waitable.timer)?;
            kernel.release_object(waitable.owner, object)?;
        }
        Ok(())
    }

    /// 時刻 `now` までに期限の来た、完了の手続きのあるタイマを、期限の順に積まれたことにして返す。
    pub(super) fn reached(&mut self, cycles: &Cycles, now: Instant) -> Vec<Reached> {
        let mut found = Vec::new();
        for (object, waitable) in &mut self.table {
            let Some(routine) = waitable.routine.as_mut().filter(|routine| routine.stage == Stage::Armed) else { continue };
            let Some(at) = cycles.expiry(waitable.timer).or(waitable.at).filter(|at| *at <= now) else { continue };
            routine.stage = Stage::Queued;
            found.push(Reached { thread: routine.thread, routine: routine.target, argument: routine.argument, rang: Rang { object: *object, set: routine.set, at } });
        }
        found.sort_by_key(|reached| reached.rang.at);
        found
    }

    /// 積まれた `rang` の手続きを呼ぶか。止めたか設定し直したタイマのものなら偽。
    pub(super) fn deliver(&mut self, rang: &Rang, cycles: &Cycles) -> bool {
        let Some(waitable) = self.table.get_mut(&rang.object) else { return self.orphans.remove(&rang.set) };
        let Some(routine) = waitable.routine.as_mut().filter(|routine| routine.set == rang.set) else { return false };
        routine.stage = if cycles.expiry(waitable.timer).is_some() { Stage::Armed } else { Stage::Done };
        true
    }

    /// スレッド `thread` が終わったので、完了の手続きをつけて設定したタイマを止める。`(process, alive)` は、そのプロセスと、まだ動いているか (終われば、
    /// 作った kome のタイマは残っていない)。
    pub(in crate::win) fn thread_ended(&mut self, cycles: &mut Cycles, kernel: &mut Kernel, thread: ThreadId, (process, alive): (ProcessId, bool)) -> Result<(), End> {
        for waitable in self.table.values_mut().filter(|waitable| waitable.routine.is_some_and(|routine| routine.thread == thread)) {
            waitable.at = None;
            waitable.routine = None;
            cycles.take(waitable.timer);
            if alive || waitable.owner != process {
                kernel.disarm_timer(waitable.timer)?;
            }
        }
        Ok(())
    }

    /// 終わったプロセス `ended` が作ったタイマ (kome のタイマは終わりと共に消えた) を、`holder` の答える、ハンドルを持つ他のプロセスに作り直す。
    ///
    /// # 契約
    /// - 前: `ended` は kome で終わり、時刻はその後に進んでいない。`ended` のハンドルは数え終え、残るタイマは他のプロセスがハンドルを持つ @caller
    /// - 拒む: ハンドルを持つプロセスが無ければ `state` の失敗。kome の資源が尽きれば `Limit`
    /// - 後: `ended` の作ったタイマは無く、動いていたものは同じ時刻に (周期も続けて) 合図する @test(sake::guests timershare::the_default_host_matches_windows)
    /// - 変える: self, cycles, kernel
    /// - 失敗: 変えうる self, cycles, kernel — 一部を移した後で止まる
    pub(in crate::win) fn owner_ended(&mut self, cycles: &mut Cycles, kernel: &mut Kernel, ended: ProcessId, holder: impl Fn(ObjectId) -> Option<ProcessId>) -> Result<(), End> {
        for (object, waitable) in &mut self.table {
            if waitable.owner != ended {
                continue;
            }
            let owner = holder(*object).ok_or(state("待機可能タイマのハンドルを持つプロセスが無い"))?;
            let timer = attached(kernel, owner, *object)?.ok_or(End::Limit(Resource::Timers))?;
            let cycle = cycles.take(waitable.timer);
            // 合わせた時刻が過ぎていれば、kome は通知を終えている。
            let next = cycle.map_or(waitable.at, |cycle| Some(Instant::from_nanos(cycle.pace.expiry())));
            if let Some(at) = next.filter(|at| *at > kernel.now()) {
                kernel.arm_timer(timer, at, None)?;
            }
            cycles.set(timer, cycle.map(|cycle| Cycle { process: owner, ..cycle }));
            *waitable = Waitable { timer, owner, ..*waitable };
        }
        Ok(())
    }
}

/// `CreateWaitableTimerA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`) の、止まって合図の無いタイマの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (Va, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateWaitableTimerA", (security, name.into()), Recipe::Timer { mode: mode(manual.0 != 0), grid: Grid::Interrupts })
}

/// `CreateWaitableTimerW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`) の、止まって合図の無いタイマの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (Va, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateWaitableTimerW", (security, name.into()), Recipe::Timer { mode: mode(manual.0 != 0), grid: Grid::Interrupts })
}

/// CreateWaitableTimerEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_WAITABLE_TIMER_MANUAL_RESET (1) と CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (2) の外のビットがあれば None
/// - 後: 1 があれば手動のタイマ、2 があれば期限そのものに合わせるタイマ @kani(waitable_flags) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !3 != 0 { None } else { Some(Recipe::Timer { mode: mode(flags & 1 != 0), grid: if flags & 2 != 0 { Grid::Fine } else { Grid::Interrupts } }) }
}

/// `CreateWaitableTimerExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のタイマの [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (Va, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateWaitableTimerExA", (security, name.into()), recipe, access)
}

/// `CreateWaitableTimerExW`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のタイマの [`named::create`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (Va, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateWaitableTimerExW", (security, name.into()), recipe, access)
}

/// `OpenWaitableTimerA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: タイマの [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    named::open(ctx, "OpenWaitableTimerA", Kind::Timer, (access, inherit, name.into()))
}

/// `OpenWaitableTimerW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: タイマの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    named::open(ctx, "OpenWaitableTimerW", Kind::Timer, (access, inherit, name.into()))
}

/// タイマの状態を変える権利のビット (TIMER_MODIFY_STATE。他の種類のハンドルでも、同じビットの権利を見る)。
const MODIFY_STATE: u32 = 0x2;

/// タイマでないハンドルの最後のエラー。`changes` は 2 のビットの権利があるか。
///
/// # 契約
/// - 後: 権利が無ければ (種類より先に) ERROR_ACCESS_DENIED、あれば ERROR_INVALID_HANDLE @kani(waitable_other_kinds) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽はどちらでも
const fn other_kind(changes: bool) -> WinError {
    if changes { WinError::INVALID_HANDLE } else { WinError::ACCESS_DENIED }
}

/// ハンドル `handle` の待機可能タイマの合図。
///
/// # 契約
/// - 拒む: 疑似ハンドルかレジストリのキーなら `Unsupported`。ハンドルに 2 のビットの権利 (タイマなら状態を変える権利) が無ければ (種類より先に) ERROR_ACCESS_DENIED、待機可能タイマでないか無いハンドルは ERROR_INVALID_HANDLE
/// - 後: タイマの合図 @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn timer_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Result<ObjectId, WinError>, End> {
    pseudo(api, handle)?;
    Ok(match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Timer(timer)) => timer.rights.changes().map(|()| timer.object),
        Some(Object::Event(signal) | Object::Semaphore(signal)) => signal.rights.changes().and(Err(WinError::INVALID_HANDLE)),
        Some(Object::Mutex(mutex)) => mutex.rights.changes().and(Err(WinError::INVALID_HANDLE)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Thread(ThreadRef { access, .. }) | Object::Process(access) | Object::Token(access)) => Err(other_kind(access & MODIFY_STATE != 0)),
        Some(Object::File(key)) => Err(other_kind(ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.writable())),
        Some(Object::Pipe(end)) => Err(other_kind(ctx.dll().pipes.rights(end)?.has(pipe::Rights::WRITE))),
        Some(Object::Section(_, rights)) => Err(other_kind(rights != SectionRights::Read)),
        // FILE_LIST_DIRECTORY と SYNCHRONIZE で開いたディレクトリ。
        Some(Object::Change(_)) => Err(other_kind(false)),
        // 全ての権利で作ったもの。
        Some(Object::Null | Object::ConsoleOutput(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Socket(_) | Object::Snapshot(_) | Object::Port(_)) => Err(other_kind(true)),
        None => Err(WinError::INVALID_HANDLE),
    })
}

/// 理由 (REASON_CONTEXT) の一つの文字列か、文字列の並びの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reasoned {
    /// 文字列を一つ指す (POWER_REQUEST_CONTEXT_SIMPLE_STRING)。
    Simple,
    /// モジュールの文字列の番号と、埋め込む文字列の並び (POWER_REQUEST_CONTEXT_DETAILED_STRING)。
    Detailed,
    /// 理由を言わない (DIAGNOSTIC_REASON_NOT_SPECIFIED)。
    Unspecified,
}

/// 版 `version` と旗 `flags` の理由の示し方。無いものは `None`。
const fn reasoned(version: u32, flags: u32) -> Option<Reasoned> {
    match (version, flags) {
        (0, 1) => Some(Reasoned::Simple),
        (0, 2) => Some(Reasoned::Detailed),
        (0, 0x8000_0000) => Some(Reasoned::Unspecified),
        _ => None,
    }
}

/// 番地 `reason` の理由 (REASON_CONTEXT) を確かめる。拒むなら、その答え。理由は省電力の記録に出るだけで、タイマの動きは
/// 理由の無い復帰の指定と同じ。呼び出し元で読むので、触れない番地は access violation になる。旗、版、示し方ごとの中身の
/// 順に読む (guest/timerapc.golden の reason の行)。
fn explained(ctx: &mut Ctx<'_, '_, Kernel32>, reason: Va) -> Result<Option<Reply>, End> {
    let flags = match ctx.read_or_raise::<u32>(reason.wrapping_add(4))? {
        Ok(flags) => flags,
        Err(reply) => return Ok(Some(reply)),
    };
    let [version, _, first] = match ctx.read_or_raise::<[u32; 3]>(reason)? {
        Ok(words) => words,
        Err(reply) => return Ok(Some(reply)),
    };
    let refused = match reasoned(version, flags) {
        None => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Unspecified) => None,
        Some(Reasoned::Simple) if first == 0 => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Simple) if first & 1 != 0 => Some(WinError::MISALIGNED_REASON),
        Some(Reasoned::Simple) => match blank(ctx, Va::new(first))? {
            Ok(true) => Some(WinError::INVALID_PARAMETER),
            Ok(false) => None,
            Err(reply) => return Ok(Some(reply)),
        },
        Some(Reasoned::Detailed) => {
            let [.., count, strings] = match ctx.read_or_raise::<[u32; 6]>(reason)? {
                Ok(words) => words,
                Err(reply) => return Ok(Some(reply)),
            };
            let mut entry = Va::new(strings);
            for _ in 0..count {
                let string = match ctx.read_or_raise::<u32>(entry)? {
                    Ok(string) => string,
                    Err(reply) => return Ok(Some(reply)),
                };
                if let Err(reply) = blank(ctx, Va::new(string))? {
                    return Ok(Some(reply));
                }
                entry = entry.wrapping_add(4);
            }
            None
        }
    };
    match refused {
        Some(error) => ctx.fail(error, FALSE).map(Some),
        None => Ok(None),
    }
}

/// 番地 `at` の理由の文字列が空か。読めなければ access violation の答え。
fn blank(ctx: &mut Ctx<'_, '_, Kernel32>, at: Va) -> Result<Result<bool, Reply>, End> {
    let eip = ctx.at().eip;
    Ok(match abi::read_wide(ctx.process(), ctx.env(), at, LONGEST_REASON).or_fault()? {
        Ok(text) => Ok(text.is_some_and(|text| text.units().is_empty())),
        Err(fault) => Err(Reply::Raise(access_violation(eip, fault))),
    })
}

/// タイマの設定。
#[derive(Clone, Copy, Debug)]
struct Setting {
    /// 期限 (100 ナノ秒単位の `i64`) の番地。
    due: Va,
    /// 周期。
    period: Period,
    /// 完了の手続きの番地 (0 なら無し)。
    routine: Va,
    /// 完了の手続きに渡す値。
    argument: Param,
    /// 省電力から復帰させるか。
    resume: Bool32,
}

/// `SetWaitableTimer(タイマ, 期限, 周期, 完了の手続き, 渡す値, 復帰)`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Period, Va, Param, Bool32)) -> Result<Reply, End>)]
fn set_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, due, period, routine, argument, resume): (Handle, Va, Period, Va, Param, Bool32)) -> Result<Reply, End> {
    set(ctx, "SetWaitableTimer", handle, Setting { due, period, routine, argument, resume })
}

/// `SetWaitableTimerEx(タイマ, 期限, 周期, 完了の手続き, 渡す値, 理由, 遅れてよいミリ秒)`。遅れてよい時間は、期限の時計の割り込みで合図するので使わない。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Period, Va, Param, Va, Millis)) -> Result<Reply, End>)]
fn set_waitable_timer_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, due, period, routine, argument, reason, _tolerable): (Handle, Va, Period, Va, Param, Va, Millis)) -> Result<Reply, End> {
    // 負の周期は理由を読む前に断る (reason unreadable period)。
    if cycle_period(period).is_err() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let explaining = reason.get() != 0;
    if explaining && let Some(reply) = explained(ctx, reason)? {
        return Ok(reply);
    }
    set(ctx, "SetWaitableTimerEx", handle, Setting { due, period, routine, argument, resume: Bool32(if explaining { TRUE } else { FALSE }) })
}

/// 待機可能タイマ `handle` を `setting` に合わせる (`api` は拒むときの名前)。
///
/// 合図を 0 に戻し、期限 ([`due_instant`]) 以後の最初の時計の割り込み ([`expiry_nanos`]。高分解能のタイマは期限そのもの) にタイマを合わせ、周期が正なら
/// その周期で繰り返す ([`crate::win::kernel32::cycles`])。前の設定と、積まれて呼ばれていない完了の手続きは外れる。完了の手続きは、呼んだスレッドが
/// 警告可能に待つときに呼ぶ ([`crate::win::kernel32::apc`])。
///
/// # 契約
/// - 拒む: 期限を読めなければアクセス違反の返事。期限の列の席が取れなければ何も変えずに ERROR_NO_SYSTEM_RESOURCES で FALSE
/// - 後: TRUE で、最後のエラーは 0。復帰の指定があれば ERROR_NOT_SUPPORTED。負の周期なら (ハンドルより先に) ERROR_INVALID_PARAMETER、タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests waitcycle::the_default_host_matches_windows) @test(sake::guests timerapc::the_default_host_matches_windows)
fn set(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, setting: Setting) -> Result<Reply, End> {
    let Ok(period) = cycle_period(setting.period) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let object = match timer_of(ctx, api, handle.0)? {
        Ok(object) => object,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let raw = match ctx.read_or_raise::<[u8; 8]>(setting.due)? {
        Ok(raw) => i64::from_le_bytes(raw),
        Err(reply) => return Ok(reply),
    };
    let wall = ctx.env().host.wall().utc;
    let due = due_instant(ctx.now(), wall, raw);
    let (process, thread) = (ctx.process(), ctx.thread());
    let waitable = *ctx.dll().waitables.table.get(&object).ok_or(state("待機可能タイマの状態が無い"))?;
    let interval = waitable.grid.interval(&ctx.core().periods);
    // 今ちょうどの割り込みも、次に時刻を進めるときに通知する。時刻が過ぎたことと通知したことを同じにする ([`Waitables::owner_ended`])。
    let expiry = Instant::from_nanos(expiry_nanos(due.nanos(), interval).max(ctx.now().nanos().saturating_add(1)));
    if or_limit(ctx.env().kernel.arm_timer(waitable.timer, expiry, None))?.is_err() {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    }
    let (Kernel32 { waitables, .. }, core, env) = ctx.parts();
    let routine = if setting.routine.get() == 0 {
        None
    } else {
        waitables.sets = waitables.sets.checked_add(1).ok_or(state("完了の手続きを設定した数"))?;
        Some(Routine { thread, target: setting.routine, argument: setting.argument.0, set: waitables.sets, stage: Stage::Armed })
    };
    waitables.table.insert(object, Waitable { at: Some(expiry), routine, ..waitable });
    core.cycles.set(waitable.timer, period.map(|period| Cycle { process: waitable.owner, object, grid: waitable.grid, pace: Pace { due: due.nanos(), period, interval } }));
    env.kernel.signal(process, object, SignalOp::Set(0))?;
    ctx.set_last_error(if setting.resume.0 == 0 { WinError::SUCCESS } else { WinError::NOT_SUPPORTED })?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 疑似ハンドルかレジストリのキーなら `Unsupported`
/// - 後: 待機可能タイマならタイマを (周期の繰り返しも) 止めて (合図はそのまま) TRUE。最後のエラーは変えない @test(sake::guests waittimer::the_default_host_matches_windows)。タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn cancel_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let object = match timer_of(ctx, "CancelWaitableTimer", handle.0)? {
        Ok(object) => object,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let waitable = ctx.dll_mut().waitables.table.get_mut(&object).ok_or(state("待機可能タイマの状態が無い"))?;
    waitable.at = None;
    waitable.routine = None;
    let timer = waitable.timer;
    ctx.parts().1.cycles.take(timer);
    let armed = ctx.env().kernel.disarm_timer(timer)?;
    Ok(Reply::Return(cancel_reply(armed)))
}

#[cfg(kani)]
mod proofs;
