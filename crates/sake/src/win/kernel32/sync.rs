//! クリティカルセクション (kernel32 の `InitializeCriticalSection` などの族)。
//!
//! 所有の状態 (持ち主、再入の数、待っているスレッドの数) はホストが持ち、ゲストの
//! `RTL_CRITICAL_SECTION` の欄 (LockCount・RecursionCount・OwningThread) へ、変わるたびに
//! Windows (Vista 以降) と同じ形で書き写す (一度でもスレッドが待ったセクションは LockSemaphore も -1)。待つスレッドは、セクションごとの自動で戻る
//! 合図を待つ。抜けるときに待つスレッドがあれば一つを起こし、起きたスレッドは入り直す
//! (Windows と同じく、起こしたスレッドへ所有を渡さない)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::{Pending, Reply, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::Va;
use kome::Resource;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::kernel32::Kernel32;

/// クリティカルセクションの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "InitializeCriticalSection", initialize_critical_section),
    api!(Kernel32, "InitializeCriticalSectionAndSpinCount", initialize_critical_section_and_spin_count),
    api!(Kernel32, "DeleteCriticalSection", delete_critical_section),
    api!(Kernel32, "EnterCriticalSection", enter_critical_section),
    api!(Kernel32, "TryEnterCriticalSection", try_enter_critical_section),
    api!(Kernel32, "LeaveCriticalSection", leave_critical_section),
];

/// `RTL_CRITICAL_SECTION` の欄の位置。
const DEBUG_INFO: u32 = 0;
const LOCK_COUNT: u32 = 4;
const RECURSION_COUNT: u32 = 8;
const OWNING_THREAD: u32 = 12;
const LOCK_SEMAPHORE: u32 = 16;
const SPIN_COUNT: u32 = 20;
/// 構造の大きさ。
const SECTION_LEN: usize = 24;

/// Windows 8 以降の `InitializeCriticalSection` が置く値。DebugInfo は「記録なし」の印 (-1)。
const NO_DEBUG_INFO: u32 = 0xFFFF_FFFF;
/// 一度でもスレッドが待ったセクションの LockSemaphore。
const CONTENDED: u32 = 0xFFFF_FFFF;
/// 回る回数の欄 (既定の初期化が置く、回る回数を動的に決める印と回数)。
const DEFAULT_SPIN: u32 = 0x0200_07D0;

/// クリティカルセクションの SpinCount の欄に置く値。引数から作るときは [`given_spin`] で決める。
#[derive(Clone, Copy)]
pub(super) struct Spin(u32);

impl FromArg for Spin {
    /// 篩型で絞らない: 渡す回数はゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> Spin)]
    fn from_arg(raw: u32) -> Self {
        Spin(given_spin(raw))
    }
}
/// 回る回数を渡す初期化が欄に残す、渡した回数のビット (上位の 8 ビットは印の場所で、渡した値からは落とす。
/// 落とした後が 0 なら既定の初期化と同じ印と回数。guest/spincount.golden)。
const SPIN_BITS: u32 = 0x00FF_FFFF;

/// 回る回数を渡す初期化が SpinCount に置く値。
///
/// # 契約
/// - 後: `spin` の下位 24 ビット。それが 0 なら既定の印と回数 (どちらも 0 でない) @test(sake::guests spincount::the_default_host_matches_windows) @kani(given_spin_bits)
#[flux_rs::sig(fn(u32) -> u32{v: v != 0})]
const fn given_spin(spin: u32) -> u32 {
    let given = spin & SPIN_BITS;
    if given == 0 { DEFAULT_SPIN } else { given }
}

/// LockCount の下位 2 ビット: 0 ビット目が 1 なら持ち主が無く、1 ビット目が 1 なら起こした
/// スレッドが無い。残りのビットは待つスレッドの数の 1 の補数を 4 倍した値。
const UNLOCKED_BIT: u32 = 1;
const NONE_WOKEN_BIT: u32 = 2;

/// 一つのクリティカルセクション。
#[derive(Debug)]
pub(in crate::win) struct Section {
    /// 持ち主のスレッド ID。
    owner: Option<u32>,
    /// 持ち主が入った回数。
    recursion: u32,
    /// 合図を待っているスレッドの数。
    waiters: u32,
    /// 抜けたときに起こしたスレッドが、まだ入り直していない。
    woken: bool,
    /// 一度でもスレッドが待った (Windows はそれ以後 LockSemaphore を -1 にしておく)。
    contended: bool,
    /// 待つスレッドを起こす合図。
    wake: ObjectId,
}

impl Section {
    /// ゲストの LockCount の欄の値。
    ///
    /// # 契約
    /// - 後: ゲストの LockCount の欄の値 (待つスレッドの数の補数を 2 ビット上げ、起こしていなければビット 1、持ち主が無ければビット 0)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn lock_count(&self) -> u32 {
        let unlocked = if self.owner.is_none() { UNLOCKED_BIT } else { 0 };
        let none_woken = if self.woken { 0 } else { NONE_WOKEN_BIT };
        ((!self.waiters) << 2) | none_woken | unlocked
    }
}

/// 呼んだスレッドの Windows のスレッド ID。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの Windows のスレッド ID
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, ThreadId) -> Result<u32, End>)]
pub(in crate::win) fn caller(ctx: &Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<u32, End> {
    ctx.core().threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))
}

/// 状態をゲストの欄へ書き写す。書けなければアクセス違反の例外。
///
/// # 契約
/// - 拒む: クリティカルセクションの状態が無ければ `End`
/// - 後: 状態 (LockCount、RecursionCount、OwningThread、LockSemaphore) をゲストの欄へ書き写す。書けなければ access violation の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Option<Reply>, End>)]
fn mirror(ctx: &mut Ctx<'_, '_, Kernel32>, at: Va, eip: u32) -> Result<Option<Reply>, End> {
    let section = ctx.dll().sections.get(&at.get()).ok_or(state("クリティカルセクションの状態が無い"))?;
    let fields = [
        (LOCK_COUNT, section.lock_count()),
        (RECURSION_COUNT, section.recursion),
        (OWNING_THREAD, section.owner.unwrap_or(0)),
        (LOCK_SEMAPHORE, if section.contended { CONTENDED } else { 0 }),
    ];
    let written = fields.iter().try_for_each(|&(offset, value)| abi::write_u32(ctx.process(), ctx.env(), at.wrapping_add(offset), value)).or_fault()?;
    Ok(written.err().map(|fault| Reply::Raise(access_violation(eip, fault))))
}

/// 初期化していないクリティカルセクションを渡された。
///
/// # 契約
/// - 後: 初期化していないクリティカルセクションを扱わない `End`
fn unknown(api: &'static str) -> End {
    unsupported(api, Kernel32Case::UninitializedCriticalSection)
}

/// # 契約
/// - 拒む: 初期化済み、または起こす合図を作れなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、起こす合図と状態を作って 0。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で合図を作れずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn initialize_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSection", Va::new(cs), Spin(DEFAULT_SPIN))?.unwrap_or(Reply::Return(0)))
}

/// # 契約
/// - 拒む: 初期化済み、または起こす合図を作れなければ `End`
/// - 後: InitializeCriticalSection と同じ欄で、SpinCount は渡した回数の下位 24 ビット (0 なら既定の印と回数)。TRUE を返し、最後のエラーは変えない。書けなければ access violation @test(sake::guests spincount::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で合図を作れずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize_critical_section_and_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin): (Va, Spin)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSectionAndSpinCount", cs, spin)?.unwrap_or(Reply::Return(TRUE)))
}

/// 欄を初期化して状態を作る (二つの初期化の共通)。
///
/// # 契約
/// - 拒む: 初期化済み、または起こす合図を作れなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount は `spin`)、起こす合図と状態を作って `None`。書けなければ access violation の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で合図を作れずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: Va, Spin(spin): Spin) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let at = ctx.at();
    let cs = base.get();
    if ctx.dll().sections.contains_key(&cs) {
        return Err(unsupported(api, Kernel32Case::ReinitializeCriticalSection));
    }
    let mut image = [0u8; SECTION_LEN];
    for (offset, value) in [(DEBUG_INFO, NO_DEBUG_INFO), (LOCK_COUNT, 0xFFFF_FFFF), (LOCK_SEMAPHORE, 0), (SPIN_COUNT, spin)] {
        let start = usize::try_from(offset).map_err(|_| state("欄の位置"))?;
        let end = start.checked_add(4).ok_or(state("欄の位置"))?;
        image.get_mut(start..end).ok_or(state("欄の位置"))?.copy_from_slice(&value.to_le_bytes());
    }
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), base, &image).or_fault()? {
        return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
    }
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let wake = match or_limit(ctx.env().kernel.create_object(process, spec))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    ctx.dll_mut().sections.insert(cs, Section { owner: None, recursion: 0, waiters: 0, woken: false, contended: false, wake });
    Ok(None)
}

/// # 契約
/// - 拒む: 初期化していない、待つスレッドがある、他のスレッドが持つ、または合図を手放せなければ `End`
/// - 後: 状態と起こす合図を手放し、ゲストの欄を 0 にして 0。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を消した後で合図を手放せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn delete_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "DeleteCriticalSection";
    let section = ctx.dll().sections.get(&cs).ok_or(unknown(API))?;
    if section.waiters != 0 {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
    }
    if section.owner.is_some_and(|owner| Some(owner) != caller(ctx, ctx.thread()).ok()) {
        return Err(unsupported(API, Kernel32Case::DeleteCriticalSectionOwnedElsewhere));
    }
    let wake = section.wake;
    ctx.dll_mut().sections.remove(&cs);
    ctx.env().kernel.release_object(process, wake)?;
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(cs), &[0u8; SECTION_LEN]).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(0))
}

/// 入れるなら入る (持ち主が無いか、自分が持ち主)。入れたか。
///
/// # 契約
/// - 拒む: 状態が無い、または入った回数があふれれば `End` で何も変えない
/// - 後: 持ち主が無いか自分なら入って (入った回数を足して) `true`、他のスレッドが持てば何もせず `false`
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<bool, End>)]
fn acquire(ctx: &mut Ctx<'_, '_, Kernel32>, cs: u32, me: u32) -> Result<bool, End> {
    let section = ctx.dll_mut().sections.get_mut(&cs).ok_or(state("クリティカルセクションの状態が無い"))?;
    // 借りた欄を読みながら同じ欄へ書くと Flux が止まるので、先に写す。
    let owner = section.owner;
    match owner {
        None => {
            section.owner = Some(me);
            section.recursion = 1;
            Ok(true)
        }
        Some(owner) if owner == me => {
            section.recursion = section.recursion.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
            Ok(true)
        }
        Some(_) => Ok(false),
    }
}

/// 入る。入れるまで合図を待つ。`retry` は、起こされたスレッドが入り直すとき。
///
/// # 契約
/// - 拒む: 初期化していない、待つスレッドの数が合わない、資源が足りない、または合図の待ちが合図以外で解ければ `End`
/// - 後: 入れれば入って状態を書き写し 0。入れなければ待つスレッドに数え、合図を待つ (待ちが解けたら入り直す)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待つスレッドに数えた後で止まる
/// - 順序: 待つスレッドに数えて書き写してから待つ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, bool) -> Result<Reply, End>)]
pub(in crate::win) fn enter(ctx: &mut Ctx<'_, '_, Kernel32>, cs: u32, retry: bool) -> Result<Reply, End> {
    let at = ctx.at();
    let thread = ctx.thread();
    let me = caller(ctx, ctx.thread())?;
    let mut retry = retry;
    loop {
        let section = ctx.dll_mut().sections.get_mut(&cs).ok_or(unknown("EnterCriticalSection"))?;
        if retry {
            section.waiters = section.waiters.checked_sub(1).ok_or(state("待つスレッドの数"))?;
            section.woken = false;
        }
        if acquire(ctx, cs, me)? {
            return Ok(mirror(ctx, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(0)));
        }
        let section = ctx.dll_mut().sections.get_mut(&cs).ok_or(state("クリティカルセクションの状態が無い"))?;
        section.waiters = section.waiters.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        section.contended = true;
        let wake = section.wake;
        if let Some(raised) = mirror(ctx, Va::new(cs), at.eip)? {
            return Ok(raised);
        }
        match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Section { cs })),
            Ok(WaitStart::Done(WaitOutcome::Signaled { .. })) => retry = true,
            Ok(WaitStart::Done(WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted)) => {
                return Err(state("期限の無い一つの合図の待機が合図以外で解けた"));
            }
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
}

/// 待っていたスレッドが起こされた。入り直す。
///
/// # 契約
/// - 拒む: 合図以外で解けた、または入り直せなければ `End`
/// - 後: 起こされたスレッドが入り直す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入り直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, WaitOutcome) -> Result<Reply, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, cs: u32, outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => enter(ctx, cs, true),
        WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted => {
            Err(state("期限の無い一つの合図の待機が合図以外で解けた"))
        }
    }
}

/// 待ったまま終わったスレッドを、待つスレッドの数から除く。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `End` で何も変えない
/// - 後: 待ったまま終わったスレッドを待つスレッドの数から除く (状態が無ければ何もしない)
/// - 変える: kernel32
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Kernel32, u32) -> Result<(), End>)]
pub(in crate::win) fn abandon(kernel32: &mut Kernel32, cs: u32) -> Result<(), End> {
    if let Some(section) = kernel32.sections.get_mut(&cs) {
        section.waiters = section.waiters.checked_sub(1).ok_or(state("待つスレッドの数"))?;
    }
    Ok(())
}

/// # 契約
/// - 拒む: 入れなければ `End`
/// - 後: EnterCriticalSection: 入るまで待つ
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待つスレッドに数えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn enter_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    enter(ctx, cs, false)
}

/// # 契約
/// - 拒む: 初期化していない、または状態を書き写せなければ `End`
/// - 後: 入れれば入って書き写し TRUE、入れなければ何もせず FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入った後で書き写せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn try_enter_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "TryEnterCriticalSection";
    if !ctx.dll().sections.contains_key(&cs) {
        return Err(unknown(API));
    }
    let me = caller(ctx, ctx.thread())?;
    if !acquire(ctx, cs, me)? {
        return Ok(Reply::Return(FALSE));
    }
    Ok(mirror(ctx, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: 初期化していない、持っていないスレッドが抜ける、または合図を送れなければ `End`
/// - 後: 入った回数を減らし、0 になれば持ち主を外し、待つスレッドがいて起こしていなければ一つ起こす。状態を書き写して 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で止まる
/// - 順序: 持ち主を外してから起こす
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn leave_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "LeaveCriticalSection";
    let me = caller(ctx, ctx.thread())?;
    let section = ctx.dll_mut().sections.get_mut(&cs).ok_or(unknown(API))?;
    if section.owner != Some(me) {
        return Err(unsupported(API, Kernel32Case::LeaveByNonOwner));
    }
    section.recursion = section.recursion.checked_sub(1).ok_or(state("入った回数"))?;
    if section.recursion == 0 {
        section.owner = None;
        if section.waiters != 0 && !section.woken {
            section.woken = true;
            let wake = section.wake;
            ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
        }
    }
    Ok(mirror(ctx, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(0)))
}

#[cfg(kani)]
mod proofs;
