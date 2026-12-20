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

use crate::win::api::{Api, api, unsupported};
use crate::win::{Pending, Reply, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// クリティカルセクションの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "InitializeCriticalSection", initialize_critical_section),
    api!(Kernel32, "DeleteCriticalSection", delete_critical_section),
];

/// `RTL_CRITICAL_SECTION` の欄の位置。
const DEBUG_INFO: u32 = 0;
const LOCK_COUNT: u32 = 4;
const LOCK_SEMAPHORE: u32 = 16;
const SPIN_COUNT: u32 = 20;
/// 構造の大きさ。
const SECTION_LEN: usize = 24;

/// Windows 8 以降の `InitializeCriticalSection` が置く値。DebugInfo は「記録なし」の印 (-1)。
const NO_DEBUG_INFO: u32 = 0xFFFF_FFFF;
/// 回る回数の欄 (既定の初期化が置く、回る回数を動的に決める印と回数)。
const DEFAULT_SPIN: u32 = 0x0200_07D0;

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

/// 前の合図を手放してよいか: 欄 LockCount の待つスレッドが、待ったまま終わったスレッド `abandoned` の他に無い
/// (初期化し直しと削除が使う。待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける)。
///
/// # 契約
/// - 後: 待つスレッドの数が `abandoned` 以下なら真
///
/// 篩型で絞らない: どの LockCount の値と数でも呼べる (比べるだけ)
#[flux_rs::sig(fn(u32, u32) -> bool)]
const fn unwaited(lock_count: u32, abandoned: u32) -> bool {
    waiters(lock_count) <= abandoned
}

/// 初期化した構造の 24 バイト (DebugInfo は記録なしの印、LockCount は -1、RecursionCount・OwningThread・LockSemaphore は 0、
/// SpinCount は既定の印と回数)。
///
/// # 契約
/// - 後: 初期化した構造の 24 バイト (欄は小さい端から)
#[flux_rs::sig(fn() -> [u8; 24])]
const fn initial_image() -> [u8; SECTION_LEN] {
    const _: () = assert!(DEBUG_INFO == 0 && LOCK_COUNT == 4 && LOCK_SEMAPHORE == 16 && SPIN_COUNT == 20 && SECTION_LEN == 24);
    let [d0, d1, d2, d3] = NO_DEBUG_INFO.to_le_bytes();
    let [l0, l1, l2, l3] = u32::MAX.to_le_bytes();
    let [s0, s1, s2, s3] = DEFAULT_SPIN.to_le_bytes();
    [d0, d1, d2, d3, l0, l1, l2, l3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, s0, s1, s2, s3]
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
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがある、または起こす合図を作れなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、起こす合図と状態を作って 0。初期化済みのセクションなら (持ったままでも) 前の合図を手放して作り直す (Windows も欄を書き直すだけ) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で合図を作れずに止まる
/// - 順序: ゲストの欄を書いてから前の合図を手放し、状態を作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn initialize_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    if let Some(abandoned) = ctx.dll().sections.get(&cs).map(|section| section.abandoned) {
        // 前の合図を待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける。
        let mut count = [0u8; 4];
        if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(cs).wrapping_add(LOCK_COUNT), &mut count).or_fault()? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        if !unwaited(u32::from_le_bytes(count), abandoned) {
            return Err(unsupported("InitializeCriticalSection", Kernel32Case::ReinitializeWaitedCriticalSection));
        }
    }
    let base = Va::new(cs);
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), base, &initial_image()).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    // 初期化し直し: 前の合図は欄からもう指されないので手放す。
    if let Some(old) = ctx.dll_mut().sections.remove(&cs) {
        ctx.env().kernel.release_object(process, old.wake)?;
    }
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let wake = match or_limit(ctx.env().kernel.create_object(process, spec))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    ctx.dll_mut().sections.insert(cs, Section { wake, abandoned: 0 });
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 初期化していない、(待ったまま終わったスレッドの他に) 待つスレッドがある、欄を読めない、または合図を手放せなければ `End`
/// - 後: 状態と起こす合図を手放し、ゲストの欄を 0 にして 0 (他のスレッドが持っていても。Windows は持ち主を確かめない) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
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
    let mut fields = [0u8; 4];
    if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(cs).wrapping_add(LOCK_COUNT), &mut fields).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if !unwaited(u32::from_le_bytes(fields), abandoned) {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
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
