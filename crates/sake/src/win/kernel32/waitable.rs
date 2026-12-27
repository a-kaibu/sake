//! 待機可能タイマ (kernel32 の `CreateWaitableTimer*`・`OpenWaitableTimer*`・`SetWaitableTimer`・`CancelWaitableTimer`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_kernel32_core::wait::timer::{cycle_period, due_nanos};
use sake_ordered::{BTreeMap, BTreeSet};

use kome::{Instant, Kernel, ObjectId, ProcessId, Resource, SignalOp, ThreadId, TimerId};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::args::{Bool32, Param, Period};
use crate::win::api::{FALSE, TRUE, pseudo, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cycles::{Cycle, Cycles, Grid, Pace};
use crate::win::kernel32::mapping::SectionRights;
use crate::win::kernel32::pipe;
use crate::win::ticks::expiry_nanos;
use crate::win::{Reply, state};

/// 待機可能タイマの状態。待つ合図 ([`crate::win::handles::Signal`]) で引く。
#[derive(Clone, Copy, Debug, Save)]
pub struct Waitable {
    /// 合図へ通知する kome のタイマ。
    #[save(1)]
    pub timer: TimerId,
    /// kome のタイマを作り、合図をタイマの分として一つ保持しているプロセス。終われば、ハンドルを持つ他のプロセスへ移す ([`owner_ended`])。
    #[save(2)]
    pub owner: ProcessId,
    /// SetWaitableTimer が合わせた、最初に通知する時刻 (合わせた時より後)。止めたか、一度も合わせていなければ `None`。
    #[save(3)]
    pub at: Option<Instant>,
    /// 期限を合わせる時計。
    #[save(4)]
    pub grid: Grid,
    /// 完了の手続き。
    #[save(5, absent = None)]
    pub routine: Option<Routine>,
}

/// 待機可能タイマの完了の手続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Routine {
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
pub struct Rang {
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
pub struct Waitables {
    /// 合図から引くタイマー。
    #[save(1)]
    pub table: BTreeMap<ObjectId, Waitable>,
    /// 完了の手続きを設定した数。積まれた手続きが、止めたか設定し直したタイマのものかを見分ける。
    #[save(2, absent = 0)]
    sets: u64,
    /// 手続きを積んだまま最後のハンドルを閉じたタイマの設定の番号。積んだ手続きは閉じても呼ばれる (guest/timerapc.golden の
    /// mixed closed)。
    #[save(3, absent = BTreeSet::new())]
    orphans: BTreeSet<u64>,
}

/// 期限 `due` (100 ナノ秒単位。負なら今からの相対、0 以上なら 1601 年からの UTC の絶対) を、今の仮想時刻
/// `now` と壁時計 `wall` (1601 年からの 100 ナノ秒) から仮想時刻にする。過ぎた絶対の期限は今。
///
/// # 契約
/// - 後: 負なら `now` に `-due` × 100 ナノ秒を足した時刻、0 以上なら `due - wall` (負なら 0) × 100 ナノ秒を足した時刻 (どちらも溢れれば最大の時刻) @test(sake::guests waittimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 期限と時刻はどの値でも (足して飽和するだけ)
const fn due_instant(now: Instant, wall: u64, due: i64) -> Instant {
    Instant::from_nanos(now.nanos().saturating_add(due_nanos(wall, due)))
}

/// `owner` の、合図 `object` へ通知する止まった kome のタイマを作り、合図をタイマの分として一つ保持する。
///
/// # 契約
/// - 前: `owner` は `object` を保持している @caller
/// - 拒む: kome の失敗なら `End`
/// - 後: 新しいタイマ。kome の資源が尽きれば None (何も残さない) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: kernel
/// - 失敗: 変えうる kernel — 作ったタイマを壊す途中で止まる
pub fn attached(kernel: &mut Kernel, owner: ProcessId, object: ObjectId) -> Result<Option<TimerId>, End> {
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
            let next = cycle.map(|cycle| Some(Instant::from_nanos(cycle.pace.expiry()))).absent(Absent::Omitted, waitable.at);
            if let Some(at) = next.filter(|at| *at > kernel.now()) {
                kernel.arm_timer(timer, at, None)?;
            }
            cycles.set(timer, cycle.map(|cycle| Cycle { process: owner, ..cycle }));
            *waitable = Waitable { timer, owner, ..*waitable };
        }
        Ok(())
    }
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
pub fn timer_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Result<ObjectId, WinError>, End> {
    pseudo(api, handle)?;
    Ok(match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Timer(timer)) => timer.rights.changes().map(|()| timer.object),
        Some(Object::Event(signal) | Object::Semaphore(signal)) => signal.rights.changes().and(Err(WinError::INVALID_HANDLE)),
        Some(Object::Mutex(mutex)) => mutex.rights.changes().and(Err(WinError::INVALID_HANDLE)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Directory(_)) => return Err(unsupported(api, Kernel32Case::DirectoryHandle)),
        Some(Object::Thread(ThreadRef { access, .. }) | Object::Process(access)) => Err(other_kind(access & MODIFY_STATE != 0)),
        Some(Object::Token(rights, _)) => Err(other_kind(rights.bits() & MODIFY_STATE != 0)),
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

/// タイマの設定。
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// 期限 (100 ナノ秒単位の `i64`) の番地。
    pub due: Va,
    /// 周期。
    pub period: Period,
    /// 完了の手続きの番地 (0 なら無し)。
    pub routine: Va,
    /// 完了の手続きに渡す値。
    pub argument: Param,
    /// 省電力から復帰させるか。
    pub resume: Bool32,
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
pub fn set(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, setting: Setting) -> Result<Reply, End> {
    let Ok(period) = cycle_period(setting.period.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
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

#[cfg(kani)]
mod proofs;
