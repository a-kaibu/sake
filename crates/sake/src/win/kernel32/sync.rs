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
use crate::win::env::Env;
use kome::ProcessId;
use sake_cpu::exec::MemFault;
use crate::win::ctx::{Ctx, FromArg};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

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
const LOCK_SEMAPHORE: u32 = 16;
const SPIN_COUNT: u32 = 20;
/// 構造の大きさ。
const SECTION_LEN: usize = 24;

/// Windows 8 以降の `InitializeCriticalSection` が置く値。DebugInfo は「記録なし」の印 (-1)。
const NO_DEBUG_INFO: u32 = 0xFFFF_FFFF;
/// 回る回数の欄 (既定の初期化が置く、回る回数を動的に決める印と回数)。
const DEFAULT_SPIN: u32 = 0x0200_07D0;
/// SpinCount の、回る回数を動的に決める印。
const DYNAMIC_SPIN: u32 = 0x0200_0000;
/// SpinCount の回る回数の部分。
const SPIN_MASK: u32 = 0x00FF_FFFF;

/// 待たせたセクションの記録 (`RTL_CRITICAL_SECTION_DEBUG`) の欄の位置: Type (下位 16 ビット)、CriticalSection、
/// ProcessLocksList (Flink・Blink)、EntryCount、ContentionCount、Flags、予備。
const RECORD_SECTION: u32 = 4;
const RECORD_LINKS: u32 = 8;
const RECORD_CONTENTIONS: u32 = 20;
/// 記録の大きさ。
const RECORD_LEN: u32 = 32;
/// 記録の置き場 (初めてスレッドが待つときに互換層がシステムの範囲に取る) の記録の数。
/// 置き場の先頭 8 バイトは記録をつなぐ列の頭 (LIST_ENTRY)、続いて記録が並ぶ。
const RECORDS: u32 = 1024;
/// 置き場の大きさ (列の頭と記録を収めるページの倍数)。
const POOL_LEN: u32 = (RECORD_LINKS + RECORDS * RECORD_LEN).div_ceil(0x1000) * 0x1000;
/// LIST_ENTRY の Blink の位置 (Flink は 0)。
const BLINK: u32 = 4;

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

/// 回る回数を渡す初期化が SpinCount に置く値。
///
/// # 契約
/// - 後: `spin` の下位 24 ビット ([`SPIN_MASK`]。上位の 8 ビットは印の場所で、渡した値からは落とす。guest/spincount.golden)。それが 0 なら既定の印と回数 (どちらも 0 でない) @test(sake::guests spincount::the_default_host_matches_windows) @kani(given_spin_bits)
#[flux_rs::sig(fn(u32) -> u32{v: v != 0})]
const fn given_spin(spin: u32) -> u32 {
    let given = spin & SPIN_MASK;
    if given == 0 { DEFAULT_SPIN } else { given }
}

/// InitializeCriticalSectionEx の旗 (CRITICAL_SECTION_NO_DEBUG_INFO と RTL_CRITICAL_SECTION_FLAG_*)。
const NO_DEBUG_INFO_FLAG: u32 = 0x0100_0000;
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
    /// 待つスレッドを起こす合図 (初めて待つか起こすときに作る。[`wake_of`])。
    wake: Option<ObjectId>,
    /// 待ったまま終わったスレッドの数 (ゲストの LockCount には数が残る)。
    abandoned: u32,
    /// 初めてスレッドが待ったときに置いた記録のアドレス (DebugInfo が指す)。
    record: Option<u32>,
}

/// 待たせたセクションの記録の置き場の使い方。Windows は初めてスレッドが待つときに記録を取り、
/// セクションの削除で返す。初期化し直しは記録を返さない (DebugInfo を記録なしの印に戻すだけ)。
#[derive(Debug, Default)]
pub(in crate::win) struct Records {
    /// 置き場のアドレス (初めてスレッドが待つときに取る)。
    pool: Option<u32>,
    /// まだ一度も使っていない記録の最初の番号。
    next: u32,
    /// 返された記録の番号 (後に返されたものから使う)。
    free: Vec<u32>,
}

/// 置き場 `pool` の `slot` 番目の記録のアドレス。
///
/// # 契約
/// - 拒む: `slot` が記録の数以上か、アドレスが 32 ビットに収まらなければ `None`
/// - 後: `pool + 8 + slot * 32`
///
/// 篩型で絞らない: 置き場のアドレスはゲストが決める (32 ビットの空間全体)
#[flux_rs::sig(fn(u32, u32) -> Option<u32>)]
const fn record_at(pool: u32, slot: u32) -> Option<u32> {
    if slot >= RECORDS {
        return None;
    }
    match (pool.checked_add(RECORD_LINKS), slot.checked_mul(RECORD_LEN)) {
        (Some(first), Some(offset)) => first.checked_add(offset),
        (None, _) | (_, None) => None,
    }
}

/// スレッドが待つときに欄へ書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Contended {
    /// 新しい SpinCount。
    spin: u32,
    /// DebugInfo に記録を付けるか (NO_DEBUG_INFO の印のセクションには付けない)。
    recorded: bool,
}

/// SpinCount が `spin` のセクションでスレッドが待つときに書くもの。回る回数を動的に決める印があれば回る回数を一つ
/// 減らし、固定した回る回数は変えない (guest/secmany.golden の contend.*: 0x020007d0 は一度待つと 0x020007cf、二度目で
/// 0x020007ce。4000 と 1 はそのまま)。
///
/// # 契約
/// - 拒む: 互換層の初期化が置かない値 (印 NO_DEBUG_INFO・DYNAMIC_SPIN・RESOURCE_TYPE の他の上位のビットか、固定した回る回数 0) は `ForeignSectionFields`、RESOURCE_TYPE の印は `ContendedResourceSection`、動的な回る回数が 0 なら `DynamicSpinCountAtZero`
/// - 後: 新しい SpinCount と、NO_DEBUG_INFO の印が無ければ記録を付けること @kani(section_wait_and_wake) @test(sake::guests secmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの SpinCount の値でも呼べる (ゲストの欄を読んだ値)
#[flux_rs::sig(fn(u32) -> Result<Contended, Kernel32Case>)]
const fn contended(spin: u32) -> Result<Contended, Kernel32Case> {
    if spin & !(SPIN_MASK | NO_DEBUG_INFO_FLAG | DYNAMIC_SPIN | RESOURCE_TYPE) != 0 {
        return Err(Kernel32Case::ForeignSectionFields);
    }
    if spin & RESOURCE_TYPE != 0 {
        return Err(Kernel32Case::ContendedResourceSection);
    }
    let recorded = spin & NO_DEBUG_INFO_FLAG == 0;
    match (spin & DYNAMIC_SPIN != 0, (spin & SPIN_MASK).checked_sub(1)) {
        (true, Some(count)) => Ok(Contended { spin: (spin & !SPIN_MASK) | count, recorded }),
        (true, None) => Err(Kernel32Case::DynamicSpinCountAtZero),
        (false, Some(_)) => Ok(Contended { spin, recorded }),
        (false, None) => Err(Kernel32Case::ForeignSectionFields),
    }
}

/// 初めてスレッドが待ったセクション `cs` の記録の 32 バイト (Type 0、CriticalSection、列のつなぎ `flink`・`blink`、
/// EntryCount 0、ContentionCount 1、Flags 0)。
///
/// # 契約
/// - 後: 記録の 32 バイト (欄は小さい端から)
///
/// 篩型で絞らない: アドレスはどの値でも (書くだけ)
#[flux_rs::sig(fn(u32, u32, u32) -> [u8; 32])]
const fn record_image(cs: u32, flink: u32, blink: u32) -> [u8; 32] {
    const _: () = assert!(RECORD_SECTION == 4 && RECORD_LINKS == 8 && RECORD_CONTENTIONS == 20 && RECORD_LEN == 32);
    let [c0, c1, c2, c3] = cs.to_le_bytes();
    let [f0, f1, f2, f3] = flink.to_le_bytes();
    let [b0, b1, b2, b3] = blink.to_le_bytes();
    [0, 0, 0, 0, c0, c1, c2, c3, f0, f1, f2, f3, b0, b1, b2, b3, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

impl Records {
    /// 置き場 `pool` から記録を一つ取る。
    ///
    /// # 契約
    /// - 拒む: 記録の番号があふれれば `End`
    /// - 後: 返された記録 (後に返されたもの) か、まだ使っていない記録のアドレス。どちらも無ければ `None` で何も変えない
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 置き場のアドレスは互換層が取った領域
    #[flux_rs::spec(fn(&mut Records, u32) -> Result<Option<u32>, End>)]
    fn take(&mut self, pool: u32) -> Result<Option<u32>, End> {
        let slot = match self.free.last() {
            Some(&slot) => slot,
            None => self.next,
        };
        let Some(address) = record_at(pool, slot) else {
            return Ok(None);
        };
        let next = if self.free.is_empty() { slot.checked_add(1).ok_or(state("記録の番号"))? } else { self.next };
        self.free.pop();
        self.next = next;
        Ok(Some(address))
    }

    /// アドレス `address` の記録を返す。
    ///
    /// # 契約
    /// - 拒む: 置き場が無いか、置き場の記録のアドレスでなければ `End` で何も変えない
    /// - 後: 記録の番号を返された記録に加える
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: アドレスは取った記録のもの
    #[flux_rs::spec(fn(&mut Records, u32) -> Result<(), End>)]
    fn give_back(&mut self, address: u32) -> Result<(), End> {
        let slot = self
            .pool
            .and_then(|pool| address.checked_sub(pool)?.checked_sub(RECORD_LINKS))
            .map(|offset| offset / RECORD_LEN)
            .ok_or(state("置き場の外の記録"))?;
        self.free.push(slot);
        Ok(())
    }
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
/// SpinCount は `spin`)。
///
/// # 契約
/// - 後: 初期化した構造の 24 バイト (欄は小さい端から)
///
/// 篩型で絞らない: 回る回数の欄はどの値でも (写すだけ)
#[flux_rs::sig(fn(u32) -> [u8; 24])]
const fn section_image(spin: u32) -> [u8; 24] {
    const _: () = assert!(DEBUG_INFO == 0 && LOCK_COUNT == 4 && LOCK_SEMAPHORE == 16 && SPIN_COUNT == 20 && SECTION_LEN == 24);
    let [d0, d1, d2, d3] = NO_DEBUG_INFO.to_le_bytes();
    let [l0, l1, l2, l3] = u32::MAX.to_le_bytes();
    let [s0, s1, s2, s3] = spin.to_le_bytes();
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
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、合図の無い状態を作って 0。初期化済みのセクションなら (持ったままでも) 前の合図を手放して作り直す (Windows も欄を書き直すだけ) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作り、前の合図を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn initialize_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSection", Va::new(cs), Spin(DEFAULT_SPIN))?.unwrap_or(Reply::Return(0)))
}

/// # 契約
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: InitializeCriticalSection と同じ欄で、SpinCount は渡した回数の下位 24 ビット (0 なら既定の印と回数)。TRUE を返し、最後のエラーは変えない。書けなければ access violation @test(sake::guests spincount::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize_critical_section_and_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin): (Va, Spin)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSectionAndSpinCount", cs, spin)?.unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: FORCE_DEBUG_INFO の旗は `Unsupported`。他は InitializeCriticalSectionAndSpinCount の拒むもの
/// - 後: `ex_request` が `Invalid` なら構造に書かずに FALSE と ERROR_INVALID_PARAMETER、`Static` なら構造に書かずに TRUE、`Fields` なら InitializeCriticalSection と同じ欄でその SpinCount を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests critsecex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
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
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount は `spin`)、合図の無い状態を作って `None`。書けなければ access violation の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: Va, Spin(spin): Spin) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let at = ctx.at();
    let cs = base.get();
    if let Some(abandoned) = ctx.dll().sections.get(&cs).map(|section| section.abandoned) {
        // 前の合図を待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける。
        let mut count = [0u8; 4];
        if let Err(fault) = abi::read_into(process, ctx.env(), base.wrapping_add(LOCK_COUNT), &mut count).or_fault()? {
            return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
        }
        if !unwaited(u32::from_le_bytes(count), abandoned) {
            return Err(unsupported(api, Kernel32Case::ReinitializeWaitedCriticalSection));
        }
    }
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), base, &section_image(spin)).or_fault()? {
        return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
    }
    // 初期化し直し: 前の合図は欄からもう指されないので手放す。
    let old = ctx.dll_mut().sections.insert(cs, Section { wake: None, abandoned: 0, record: None });
    if let Some(wake) = old.and_then(|section| section.wake) {
        ctx.env().kernel.release_object(process, wake)?;
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 初期化していない、(待ったまま終わったスレッドの他に) 待つスレッドがある、欄を読めない、または合図を手放せなければ `End`
/// - 後: 状態と (作ってあれば) 起こす合図を手放し、ゲストの欄を 0 にして 0 (他のスレッドが持っていても。Windows は持ち主を確かめない) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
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
    let (wake, abandoned, record) = ctx.dll().sections.get(&cs).map(|section| (section.wake, section.abandoned, section.record)).ok_or(unknown(API))?;
    let mut fields = [0u8; 4];
    if let Err(fault) = abi::read_into(process, ctx.env(), Va::new(cs).wrapping_add(LOCK_COUNT), &mut fields).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if !unwaited(u32::from_le_bytes(fields), abandoned) {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
    }
    if let Some(address) = record {
        if let Err(fault) = unlink_record(process, ctx.env(), address)? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        ctx.dll_mut().section_records.give_back(address)?;
    }
    ctx.dll_mut().sections.remove(&cs);
    if let Some(wake) = wake {
        ctx.env().kernel.release_object(process, wake)?;
    }
    if let Err(reply) = ctx.write_or_raise(Va::new(cs), &[0u8; SECTION_LEN])? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// 記録 `address` を記録をつなぐ列から外し、32 バイトを 0 にする (削除が記録を置き場へ返す前)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 前後の記録 (か列の頭) のつなぎを互いに向け、記録を 0 にした。触れられなければその `MemFault`
/// - 変える: env
/// - 失敗: 変えうる env — つなぎを書き換える途中で触れられない所に当たる
///
/// 篩型で絞らない: アドレスは置き場の記録のもの
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<Result<(), MemFault>, End>)]
fn unlink_record(process: ProcessId, env: &mut Env<'_>, address: u32) -> Result<Result<(), MemFault>, End> {
    let links = Va::new(address).wrapping_add(RECORD_LINKS);
    abi::batch(process, env, |memory| {
        let flink = memory.read_u32(links)?;
        let blink = memory.read_u32(links.wrapping_add(BLINK))?;
        memory.write_u32(Va::new(blink), flink)?;
        memory.write_u32(Va::new(flink).wrapping_add(BLINK), blink)?;
        memory.write(Va::new(address), &[0u8; 32])
    })
}

/// 記録の置き場をシステムの範囲に取り、記録をつなぐ列の頭を空の列 (頭が自分を指す) にする
/// (利用者の範囲の確保の並びを変えない。Windows も ntdll の中の静的な記録から使う)。
///
/// # 契約
/// - 拒む: 場所が無ければ `End::Limit`、kome の失敗なら `End`
/// - 後: 置き場を覚えてそのアドレスを返す。列の頭に触れられなければその `MemFault`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を取った後で列の頭を書けずに止まる
///
/// 篩型で絞らない: 番地はシステムの範囲のどこでも (空きの最も低い所)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Result<u32, MemFault>, End>)]
fn pool(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Result<u32, MemFault>, End> {
    let base = match needs::system_block(ctx, POOL_LEN)? {
        Ok(base) => base,
        Err(resource) => return Err(End::Limit(resource)),
    };
    let head = base.get();
    if let Err(fault) = abi::batch(ctx.process(), ctx.env(), |memory| {
        memory.write_u32(base, head)?;
        memory.write_u32(base.wrapping_add(BLINK), head)
    })? {
        return Ok(Err(fault));
    }
    ctx.dll_mut().section_records.pool = Some(head);
    Ok(Ok(head))
}

/// スレッドが待つ前に、Windows と同じく記録と SpinCount を書く: 初めて待つなら置き場から記録を取って
/// 記録をつなぐ列の終わりに加え (ContentionCount 1)、DebugInfo をその記録に向ける。記録があれば ContentionCount を
/// 一つ足す。NO_DEBUG_INFO の印のセクションには記録を付けない。SpinCount は [`contended`] の値にする (guest/csreinit.golden の
/// contended・contended2、guest/secmany.golden の contend.*)。
///
/// # 契約
/// - 拒む: DebugInfo・SpinCount が互換層の置いた形でない、[`contended`] の拒む SpinCount、記録を使い切った、または置き場を取れなければ `End` で何も変えない
/// - 後: 記録と DebugInfo・SpinCount を書いた。触れられなければその `MemFault`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取った後で書く途中で触れられない所に当たる
/// - 順序: 欄を読んで確かめてから記録を取り、記録、列のつなぎ、DebugInfo、SpinCount の順に書く
///
/// 篩型で絞らない: アドレスはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Option<u32>) -> Result<Result<(), MemFault>, End>)]
fn note_contention(ctx: &mut Ctx<'_, '_, Kernel32>, cs: u32, record: Option<u32>) -> Result<Result<(), MemFault>, End> {
    const API: &str = "EnterCriticalSection";
    let process = ctx.process();
    let section = Va::new(cs);
    let read = abi::batch(process, ctx.env(), |memory| Ok((memory.read_u32(section)?, memory.read_u32(section.wrapping_add(SPIN_COUNT))?)))?;
    let (debug_info, spin) = match read {
        Ok(fields) => fields,
        Err(fault) => return Ok(Err(fault)),
    };
    let Contended { spin, recorded } = contended(spin).map_err(|case| unsupported(API, case))?;
    if debug_info != record.unwrap_or(NO_DEBUG_INFO) {
        return Err(unsupported(API, Kernel32Case::ForeignSectionFields));
    }
    if !recorded {
        return abi::batch(process, ctx.env(), |memory| memory.write_u32(section.wrapping_add(SPIN_COUNT), spin));
    }
    let Some(address) = record else {
        let pool = match ctx.dll().section_records.pool {
            Some(pool) => pool,
            None => match pool(ctx)? {
                Ok(pool) => pool,
                Err(fault) => return Ok(Err(fault)),
            },
        };
        let address = ctx.dll_mut().section_records.take(pool)?.ok_or(unsupported(API, Kernel32Case::ContendedSectionRecordsFull))?;
        if let Some(entry) = ctx.dll_mut().sections.get_mut(&cs) {
            entry.record = Some(address);
        }
        return abi::batch(process, ctx.env(), |memory| {
            let head = Va::new(pool);
            let links = address.wrapping_add(RECORD_LINKS);
            let tail = memory.read_u32(head.wrapping_add(BLINK))?;
            memory.write(Va::new(address), &record_image(cs, pool, tail))?;
            memory.write_u32(Va::new(tail), links)?;
            memory.write_u32(head.wrapping_add(BLINK), links)?;
            memory.write_u32(section, address)?;
            memory.write_u32(section.wrapping_add(SPIN_COUNT), spin)
        });
    };
    abi::batch(process, ctx.env(), |memory| {
        let contentions = Va::new(address).wrapping_add(RECORD_CONTENTIONS);
        let count = memory.read_u32(contentions)?;
        memory.write_u32(contentions, count.wrapping_add(1))?;
        memory.write_u32(section.wrapping_add(SPIN_COUNT), spin)
    })
}

/// セクション `cs` の待つスレッドを起こす合図。無ければ作る。
///
/// 待つスレッドは数えられてから待ちに入るので、起こす側が先に来ることがある。どちらから来ても同じ合図を使う。
/// 一度も待たれないセクションには合図を作らない (体験版 47d8 は 1 万を超えるセクションを初期化する)。
///
/// # 契約
/// - 拒む: 初期化していないセクション、合図を作れなければ `End`
/// - 後: 前に作った合図。無ければ数 0・受け取ると減る合図を作って覚えたもの @test(sake::guests secmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で、セクションの状態が無いと分かった所で止まる
///
/// 篩型で絞らない: セクションの番地はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<ObjectId, End>)]
fn wake_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, cs: u32) -> Result<ObjectId, End> {
    if let Some(wake) = ctx.dll().sections.get(&cs).ok_or(unknown(api))?.wake {
        return Ok(wake);
    }
    let process = ctx.process();
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let wake = match or_limit(ctx.env().kernel.create_object(process, spec))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    ctx.dll_mut().sections.get_mut(&cs).ok_or(unknown(api))?.wake = Some(wake);
    Ok(wake)
}

/// `SectionWait(cs)`: ゲストの EnterCriticalSection が待つスレッドに数えた後で、記録と SpinCount を書き、
/// 起こされるまで待つ。
///
/// # 契約
/// - 拒む: 初期化していない、記録を書けない形 (note_contention)、資源が足りない、または合図の待ちが合図以外で解ければ `End`
/// - 後: 記録と SpinCount を書き、合図が来ていれば受け取って 0、来ていなければ合図を待つ (起こされたら 0)。欄に触れられなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で資源が足りないか合図以外で解けたと分かる
///
/// 篩型で絞らない: セクションの番地はゲストが決める。
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn section_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let at = ctx.at();
    let record = ctx.dll().sections.get(&cs).ok_or(unknown("EnterCriticalSection"))?.record;
    if let Err(fault) = note_contention(ctx, cs, record)? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let wake = wake_of(ctx, "EnterCriticalSection", cs)?;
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
    let wake = wake_of(ctx, "LeaveCriticalSection", cs)?;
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
