//! 待機可能タイマ (kernel32 の `CreateWaitableTimer*`・`OpenWaitableTimer*`・`SetWaitableTimer`・`CancelWaitableTimer`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

use std::collections::BTreeMap;
use std::num::NonZeroU64;

use kome::{Instant, Kernel, ObjectId, ProcessId, Resource, SignalMode, SignalOp, SignalSpec, TimerId};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cycles::{Cycle, Cycles, Grid, Pace};
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::mapping::SectionRights;
use crate::win::kernel32::named::{self, Recipe, mode};
use crate::win::kernel32::pipe;
use crate::win::kernel32::rights::Kind;
use crate::win::winmm::timer::expiry_nanos;
use crate::win::{Reply, state};

/// 待機可能タイマの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "CreateWaitableTimerA", create_waitable_timer_a),
    api!(Kernel32, "CreateWaitableTimerW", create_waitable_timer_w),
    api!(Kernel32, "CreateWaitableTimerExA", create_waitable_timer_ex_a),
    api!(Kernel32, "CreateWaitableTimerExW", create_waitable_timer_ex_w),
    api!(Kernel32, "OpenWaitableTimerA", open_waitable_timer_a),
    api!(Kernel32, "OpenWaitableTimerW", open_waitable_timer_w),
    api!(Kernel32, "SetWaitableTimer", set_waitable_timer),
    api!(Kernel32, "CancelWaitableTimer", cancel_waitable_timer),
];

/// 待機可能タイマの状態。待つ合図 ([`crate::win::handles::Signal`]) で引く。
#[derive(Clone, Copy, Debug)]
struct Waitable {
    /// 合図へ通知する kome のタイマ。
    timer: TimerId,
    /// kome のタイマを作り、合図をタイマの分として一つ保持しているプロセス。終われば、ハンドルを持つ他のプロセスへ移す ([`owner_ended`])。
    owner: ProcessId,
    /// SetWaitableTimer が合わせた、最初に通知する時刻 (合わせた時より後)。止めたか、一度も合わせていなければ `None`。
    at: Option<Instant>,
    /// 期限を合わせる時計。
    grid: Grid,
}

/// システム全体の待機可能タイマ。
#[derive(Debug, Default)]
pub(in crate::win) struct Waitables {
    table: BTreeMap<ObjectId, Waitable>,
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
    ctx.dll_mut().waitables.table.insert(object, Waitable { timer, owner, at: None, grid });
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
        if ended != Some(waitable.owner) {
            kernel.drop_timer(waitable.timer)?;
            kernel.release_object(waitable.owner, object)?;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (u32, u32, u32)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateWaitableTimerA", (security, (name, Chars::Ansi)), Recipe::Timer { mode: mode(manual), grid: Grid::Interrupts })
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (u32, u32, u32)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateWaitableTimerW", (security, (name, Chars::Wide)), Recipe::Timer { mode: mode(manual), grid: Grid::Interrupts })
}

/// CreateWaitableTimerEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_WAITABLE_TIMER_MANUAL_RESET (1) と CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (2) の外のビットがあれば None
/// - 後: 1 があれば手動のタイマ、2 があれば期限そのものに合わせるタイマ @kani(waitable_flags) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<Recipe>)]
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !3 != 0 { None } else { Some(Recipe::Timer { mode: mode(flags & 1), grid: if flags & 2 != 0 { Grid::Fine } else { Grid::Interrupts } }) }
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateWaitableTimerExA", (security, (name, Chars::Ansi)), recipe, access)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateWaitableTimerExW", (security, (name, Chars::Wide)), recipe, access)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    named::open(ctx, "OpenWaitableTimerA", Kind::Timer, (access, inherit, name), Chars::Ansi)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    named::open(ctx, "OpenWaitableTimerW", Kind::Timer, (access, inherit, name), Chars::Wide)
}

/// タイマの状態を変える権利のビット (TIMER_MODIFY_STATE。他の種類のハンドルでも、同じビットの権利を見る)。
const MODIFY_STATE: u32 = 0x2;

/// タイマでないハンドルの最後のエラー。`changes` は 2 のビットの権利があるか。
///
/// # 契約
/// - 後: 権利が無ければ (種類より先に) ERROR_ACCESS_DENIED、あれば ERROR_INVALID_HANDLE @kani(waitable_other_kinds) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽はどちらでも
#[flux_rs::sig(fn(bool) -> WinError)]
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
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Result<ObjectId, WinError>, End>)]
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

/// # 契約
/// - 拒む: 完了の手続き、復帰の指定なら `Unsupported`。期限を読めなければアクセス違反の返事
/// - 後: 待機可能タイマなら合図を 0 に戻し、期限 ([`due_instant`]) 以後の最初の時計の割り込み ([`expiry_nanos`]。高分解能のタイマは期限そのもの) にタイマを合わせて (前の設定は外す)、周期が正ならその周期で繰り返し ([`crate::win::kernel32::cycles`]) @test(sake::guests waitcycle::the_default_host_matches_windows)、TRUE で、最後のエラーを 0 にする @test(sake::guests waittimer::the_default_host_matches_windows)。期限の列の席が取れなければ何も変えずに ERROR_NO_SYSTEM_RESOURCES で FALSE。負の周期なら (ハンドルより先に) ERROR_INVALID_PARAMETER、タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE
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
    let object = match timer_of(ctx, API, handle)? {
        Ok(object) => object,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let raw = match ctx.read_or_raise::<[u8; 8]>(due)? {
        Ok(raw) => i64::from_le_bytes(raw),
        Err(reply) => return Ok(reply),
    };
    let wall = ctx.env().host.wall().utc;
    let due = due_instant(ctx.now(), wall, raw);
    let process = ctx.process();
    let waitable = *ctx.dll().waitables.table.get(&object).ok_or(state("待機可能タイマの状態が無い"))?;
    let interval = waitable.grid.interval(&ctx.core().periods);
    // 今ちょうどの割り込みも、次に時刻を進めるときに通知する。時刻が過ぎたことと通知したことを同じにする ([`Waitables::owner_ended`])。
    let expiry = Instant::from_nanos(expiry_nanos(due.nanos(), interval).max(ctx.now().nanos().saturating_add(1)));
    if or_limit(ctx.env().kernel.arm_timer(waitable.timer, expiry, None))?.is_err() {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    }
    ctx.dll_mut().waitables.table.insert(object, Waitable { at: Some(expiry), ..waitable });
    let core = ctx.parts().1;
    core.cycles.set(waitable.timer, period.map(|period| Cycle { process: waitable.owner, object, grid: waitable.grid, pace: Pace { due: due.nanos(), period, interval } }));
    ctx.env().kernel.signal(process, object, SignalOp::Set(0))?;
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
    let object = match timer_of(ctx, "CancelWaitableTimer", handle)? {
        Ok(object) => object,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let waitable = ctx.dll_mut().waitables.table.get_mut(&object).ok_or(state("待機可能タイマの状態が無い"))?;
    waitable.at = None;
    let timer = waitable.timer;
    ctx.parts().1.cycles.take(timer);
    let armed = ctx.env().kernel.disarm_timer(timer)?;
    Ok(Reply::Return(cancel_reply(armed)))
}

#[cfg(kani)]
mod proofs;
