//! クリティカルセクション (kernel32 の `InitializeCriticalSection`・`DeleteCriticalSection`) と、ゲストの中で動く
//! 出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口 (モジュール sake の
//! `SectionWait`・`SectionWake`)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, WaitMode, WaitOutcome, WaitStart};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Pending, Reply, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::kernel32::Kernel32;

/// クリティカルセクションの関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "InitializeCriticalSection", initialize_critical_section),
    api!(Kernel32, "InitializeCriticalSectionAndSpinCount", initialize_critical_section_and_spin_count),
    api!(Kernel32, "InitializeCriticalSectionEx", initialize_critical_section_ex),
    api!(Kernel32, "DeleteCriticalSection", delete_critical_section),
];

/// `RTL_CRITICAL_SECTION` の欄の位置。
const DEBUG_INFO: u32 = 0;
const LOCK_COUNT: u32 = 4;
const OWNING_THREAD: u32 = 12;
const LOCK_SEMAPHORE: u32 = 16;
const SPIN_COUNT: u32 = 20;
/// 構造の大きさ。
const SECTION_LEN: usize = 24;

/// Windows 8 以降の `InitializeCriticalSection` が置く値。DebugInfo は「記録なし」の印 (-1)。
const NO_DEBUG_INFO: u32 = 0xFFFF_FFFF;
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

/// InitializeCriticalSectionEx の旗 (CRITICAL_SECTION_NO_DEBUG_INFO と RTL_CRITICAL_SECTION_FLAG_*)。
const NO_DEBUG_INFO_FLAG: u32 = 0x0100_0000;
const DYNAMIC_SPIN: u32 = 0x0200_0000;
const STATIC_INIT: u32 = 0x0400_0000;
const RESOURCE_TYPE: u32 = 0x0800_0000;
const FORCE_DEBUG_INFO: u32 = 0x1000_0000;
/// 断る旗のビットと、断る回数のビット (guest/critsecex.golden)。
const REFUSED_FLAGS: u32 = 0xE000_0000;
const REFUSED_SPIN: u32 = 0xFF00_0000;

/// InitializeCriticalSectionEx の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExInit {
    /// FALSE と ERROR_INVALID_PARAMETER (構造に書かない)。
    Invalid,
    /// 構造に書かずに TRUE。
    Static,
    /// DebugInfo に ntdll の記録を置く (測っていない置き場所)。
    ForcedDebugInfo,
    /// この SpinCount で他の欄を InitializeCriticalSection と同じく書いて TRUE。
    Fields(u32),
}

/// 回る回数 `spin` と旗 `flags` の InitializeCriticalSectionEx の答え。
///
/// # 契約
/// - 後: 回る回数の上の 8 ビットか旗のビット 29-31 が立つか、NO_DEBUG_INFO と FORCE_DEBUG_INFO の組なら `Invalid`。他で STATIC_INIT なら `Static`、FORCE_DEBUG_INFO なら `ForcedDebugInfo`。他は DYNAMIC_SPIN か回る回数 0 なら既定の印と回数、そうでなければ回る回数に、NO_DEBUG_INFO と RESOURCE_TYPE の旗のビットを足した `Fields`。旗の下の 24 ビットは使わない (guest/critsecex.golden) @test(sake::guests critsecex::the_default_host_matches_windows) @kani(critical_section_ex_rules)
///
/// 篩型で絞らない: 回る回数と旗はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32) -> ExInit)]
const fn ex_request(spin: u32, flags: u32) -> ExInit {
    let both_debug = NO_DEBUG_INFO_FLAG | FORCE_DEBUG_INFO;
    if spin & REFUSED_SPIN != 0 || flags & REFUSED_FLAGS != 0 || flags & both_debug == both_debug {
        return ExInit::Invalid;
    }
    if flags & STATIC_INIT != 0 {
        return ExInit::Static;
    }
    if flags & FORCE_DEBUG_INFO != 0 {
        return ExInit::ForcedDebugInfo;
    }
    let count = if flags & DYNAMIC_SPIN != 0 || spin == 0 { DEFAULT_SPIN } else { spin };
    ExInit::Fields(count | (flags & (NO_DEBUG_INFO_FLAG | RESOURCE_TYPE)))
}

/// 一つのクリティカルセクションの、互換層が持つ部分。
#[derive(Debug)]
pub(in crate::win) struct Section {
    /// 待つスレッドを起こす合図。
    wake: ObjectId,
    /// 待ったまま終わったスレッドの数 (ゲストの LockCount には数が残る)。
    abandoned: u32,
}

/// LockCount の値の、待つスレッドの数。
///
/// # 契約
/// - 後: 上位 30 ビットの 1 の補数 (待つスレッドの数)
///
/// 篩型で絞らない: どの LockCount の値でも呼べ、Flux はビットの反転の値の範囲を知らない。
#[flux_rs::sig(fn(u32) -> u32)]
const fn waiters(lock_count: u32) -> u32 {
    (!lock_count) / 4
}

/// 呼んだスレッドの Windows のスレッド ID。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの Windows のスレッド ID
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, kome::ThreadId) -> Result<u32, End>)]
pub(in crate::win) fn caller(ctx: &Ctx<'_, '_, Kernel32>, thread: kome::ThreadId) -> Result<u32, End> {
    ctx.core().threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))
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

/// # 契約
/// - 拒む: FORCE_DEBUG_INFO の旗は `Unsupported`。他は InitializeCriticalSectionAndSpinCount の拒むもの
/// - 後: `ex_request` が `Invalid` なら構造に書かずに FALSE と ERROR_INVALID_PARAMETER、`Static` なら構造に書かずに TRUE、`Fields` なら InitializeCriticalSection と同じ欄でその SpinCount を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests critsecex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で合図を作れずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, u32, u32)) -> Result<Reply, End>)]
fn initialize_critical_section_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin, flags): (Va, u32, u32)) -> Result<Reply, End> {
    const API: &str = "InitializeCriticalSectionEx";
    match ex_request(spin, flags) {
        ExInit::Invalid => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        ExInit::Static => Ok(Reply::Return(TRUE)),
        ExInit::ForcedDebugInfo => Err(unsupported(API, Kernel32Case::ForcedDebugInfo)),
        ExInit::Fields(count) => Ok(initialize(ctx, API, cs, Spin(count))?.unwrap_or(Reply::Return(TRUE))),
    }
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
    ctx.dll_mut().sections.insert(cs, Section { wake, abandoned: 0 });
    Ok(None)
}

/// # 契約
/// - 拒む: 初期化していない、(待ったまま終わったスレッドの他に) 待つスレッドがある、他のスレッドが持つ、欄を読めない、または合図を手放せなければ `End`
/// - 後: 状態と起こす合図を手放し、ゲストの欄を 0 にして 0。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を消した後で合図を手放せずに止まる
/// - 順序: ゲストの欄 (待つスレッドの数と持ち主) を確かめてから状態を消す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn delete_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "DeleteCriticalSection";
    let (wake, abandoned) = ctx.dll().sections.get(&cs).map(|section| (section.wake, section.abandoned)).ok_or(unknown(API))?;
    let mut fields = [0u8; 12];
    if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(cs).wrapping_add(LOCK_COUNT), &mut fields).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let [lock_count, _, owner] = [0usize, 4, 8].map(|start| fields.get(start..start.saturating_add(4)).and_then(|bytes| bytes.try_into().ok()).map_or(0, u32::from_le_bytes));
    const _: () = assert!(OWNING_THREAD == LOCK_COUNT + 8);
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if waiters(lock_count) > abandoned {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
    }
    if owner != 0 && owner != caller(ctx, ctx.thread())? {
        return Err(unsupported(API, Kernel32Case::DeleteCriticalSectionOwnedElsewhere));
    }
    ctx.dll_mut().sections.remove(&cs);
    ctx.env().kernel.release_object(process, wake)?;
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(cs), &[0u8; SECTION_LEN]).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(0))
}

/// `SectionWait(cs)`: ゲストの EnterCriticalSection が待つスレッドに数えた後で、起こされるまで待つ。
///
/// # 契約
/// - 拒む: 初期化していない、資源が足りない、または合図の待ちが合図以外で解ければ `End`
/// - 後: 合図が来ていれば受け取って 0、来ていなければ合図を待つ (起こされたら 0)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で資源が足りないか合図以外で解けたと分かる
///
/// 篩型で絞らない: セクションの番地はゲストが決める。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn section_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let wake = ctx.dll().sections.get(&cs).ok_or(unknown("EnterCriticalSection"))?.wake;
    match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Section { cs })),
        Ok(WaitStart::Done(outcome)) => woken(outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `SectionWake(cs)`: ゲストの LeaveCriticalSection が、待つスレッドがあり起こしたスレッドが無いときに一つを起こす。
///
/// # 契約
/// - 拒む: 初期化していない、または合図を送れなければ `End`
/// - 後: 起こす合図を一つ送って 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を送れないと分かった所で止まる
///
/// 篩型で絞らない: セクションの番地はゲストが決める。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn section_wake(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    let wake = ctx.dll().sections.get(&cs).ok_or(unknown("LeaveCriticalSection"))?.wake;
    ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    Ok(Reply::Return(0))
}

/// 起こす合図を待った結果が、合図で解けたか (期限の無い一つの合図の待機は、合図でしか解けない)。
///
/// # 契約
/// - 後: 合図 (Signaled) なら真、他は偽
#[flux_rs::sig(fn(WaitOutcome) -> bool)]
const fn handed(outcome: WaitOutcome) -> bool {
    match outcome {
        WaitOutcome::Signaled { .. } => true,
        WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted => false,
    }
}

/// 待っていたスレッドが起こされた。ゲストへ戻り、ゲストが待つ数から抜けて入り直す。
///
/// # 契約
/// - 拒む: 合図以外で解けたら `End`
/// - 後: 0 を返す答え
pub(in crate::win) const fn woken(outcome: WaitOutcome) -> Result<Reply, End> {
    if handed(outcome) { Ok(Reply::Return(0)) } else { Err(state("期限の無い一つの合図の待機が合図以外で解けた")) }
}

/// 待ったまま終わったスレッドを覚える。Windows と同じくゲストの LockCount の待つスレッドの数は減らさない
/// (guest/tls.golden の process.detach.section.lock_count)。削除はその数を待つスレッドに数えない。
///
/// # 契約
/// - 拒む: 待ったまま終わったスレッドの数があふれれば `End` で何も変えない
/// - 後: セクションの待ったまま終わったスレッドの数を一つ足す (状態が無ければ何もしない)
/// - 変える: kernel32
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Kernel32, u32) -> Result<(), End>)]
pub(in crate::win) fn abandon(kernel32: &mut Kernel32, cs: u32) -> Result<(), End> {
    if let Some(section) = kernel32.sections.get_mut(&cs) {
        section.abandoned = section.abandoned.checked_add(1).ok_or(state("待ったまま終わったスレッドの数"))?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
