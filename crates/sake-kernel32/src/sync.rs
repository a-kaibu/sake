//! クリティカルセクション (kernel32 の `InitializeCriticalSection`・`DeleteCriticalSection`) と、ゲストの中で動く
//! 出入り (sake の kernelbase.dll、guest/crt/kernelbase.c) が待つ・起こすときに呼ぶ口 (モジュール sake の
//! `SectionWait`・`SectionWake`)。
//!
//! 所有の状態は Windows (Vista 以降) と同じくゲストの `RTL_CRITICAL_SECTION` の欄だけが持つ (LockCount・
//! RecursionCount・OwningThread、一度でもスレッドが待ったセクションは LockSemaphore も -1)。互換層が持つのは、
//! セクションごとの自動で戻る合図 (待つスレッドを起こす) だけ。抜けるスレッドは待つスレッドがあれば一つを
//! 起こし、起きたスレッドは入り直す (Windows と同じく、起こしたスレッドへ所有を渡さない)。

use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{Flags, Number};
use sake::win::cases::Kernel32Case;
use sake::win::{Reply, abi, access_violation};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::end::End;
use sake::guest::Va;
use sake::win::env::Env;
use kome::ProcessId;
use sake_cpu::exec::MemFault;
use sake::win::ctx::{Ctx, FromArg};
use sake::win::kernel32::{Kernel32, needs};
use sake_kernel32_core::critical::{DEFAULT_SPIN, ExInit, Request, SpinChange, SpinSet, Waiting, ex_request, given_spin, set_spin, unwaited};
use sake::win::kernel32::sync::shape::Shape;
use sake::win::kernel32::sync::{Section, unknown};

/// クリティカルセクションの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "InitializeCriticalSection", initialize_critical_section),
    api!(Kernel32, "InitializeCriticalSectionAndSpinCount", initialize_critical_section_and_spin_count),
    api!(Kernel32, "SetCriticalSectionSpinCount", set_critical_section_spin_count),
    api!(Kernel32, "InitializeCriticalSectionEx", initialize_critical_section_ex),
    api!(Kernel32, "DeleteCriticalSection", delete_critical_section),
];

/// クリティカルセクションの SpinCount の欄に置く値。引数から作るときは [`given_spin`] で決める。
#[derive(Clone, Copy)]
pub(super) struct Spin(u32);

impl FromArg for Spin {
    /// 篩型で絞らない: 渡す回数はゲストの値で、u32 の全ての値をとる
    fn from_arg(raw: u32) -> Self {
        Spin(given_spin(raw))
    }
}

/// # 契約
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: ゲストの欄を初期化し (DebugInfo、LockCount -1、SpinCount)、合図の無い状態を作って 0。初期化済みのセクションなら (持ったままでも) 前の合図を手放して作り直す (Windows も欄を書き直すだけ) @test(sake::guests csreinit::the_default_host_matches_windows)。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作り、前の合図を手放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn initialize_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSection", cs, Spin(DEFAULT_SPIN))?.absent(Absent::Declined, Reply::Return(0)))
}

/// # 契約
/// - 拒む: 初期化済みで (待ったまま終わったスレッドの他に) 待つスレッドがあるか、前の合図を手放せなければ `End`
/// - 後: InitializeCriticalSection と同じ欄で、SpinCount は渡した回数の下位 24 ビット (0 なら既定の印と回数)。TRUE を返し、最後のエラーは変えない。書けなければ access violation @test(sake::guests spincount::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
fn initialize_critical_section_and_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin): (Va, Spin)) -> Result<Reply, End> {
    Ok(initialize(ctx, "InitializeCriticalSectionAndSpinCount", cs, spin)?.absent(Absent::Declined, Reply::Return(TRUE)))
}

/// # 契約
/// - 拒む: FORCE_DEBUG_INFO の旗は `Unsupported`。他は InitializeCriticalSectionAndSpinCount の拒むもの
/// - 後: `ex_request` が `Invalid` なら構造に書かずに FALSE と ERROR_INVALID_PARAMETER、`Static` なら構造に書かずに TRUE、`Fields` なら InitializeCriticalSection と同じ欄でその SpinCount を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests critsecex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で前の合図を手放せずに止まる
/// - 順序: ゲストの欄を書いてから状態を作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Flags)) -> Result<Reply, End>)]
fn initialize_critical_section_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, spin, flags): (Va, Number, Flags)) -> Result<Reply, End> {
    const API: &str = "InitializeCriticalSectionEx";
    match ex_request(Request { spin: spin.0, flags: flags.0 }) {
        ExInit::Invalid => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        ExInit::Static => Ok(Reply::Return(TRUE)),
        ExInit::ForcedDebugInfo => Err(unsupported(API, Kernel32Case::ForcedDebugInfo)),
        ExInit::Fields(count) => Ok(initialize(ctx, API, cs, Spin(count))?.absent(Absent::Declined, Reply::Return(TRUE))),
    }
}

/// `SetCriticalSectionSpinCount`。
///
/// # 契約
/// - 拒む: 初期化していないセクションは `Unsupported`。欄を読み書きできなければアクセス違反の例外
/// - 後: [`set_spin`] の欄を書いて前の回数を返す。最後のエラーは変えない (guest/numaspin.golden の spin) @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄へ書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn set_critical_section_spin_count(ctx: &mut Ctx<'_, '_, Kernel32>, (cs, value): (Va, Number)) -> Result<Reply, End> {
    if !ctx.dll().sections.contains_key(&cs.get()) {
        return Err(unknown("SetCriticalSectionSpinCount"));
    }
    let field = cs.wrapping_add(Shape::of(needs::word(ctx)).spin_count());
    let old = match ctx.read_or_raise::<[u8; 4]>(field)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let SpinSet { field: new, returned } = set_spin(SpinChange { old, value: value.0 });
    Ok(Reply::after(ctx.write_or_raise(field, &new.to_le_bytes())?, Reply::Return(returned)))
}

/// 欄を初期化して状態を作る (二つの初期化の共通)。
fn initialize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, base: Va, Spin(spin): Spin) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let at = ctx.at();
    let cs = base.get();
    let shape = Shape::of(needs::word(ctx));
    if let Some(abandoned) = ctx.dll().sections.get(&cs).map(|section| section.abandoned) {
        // 前の合図を待つスレッドがあれば、Windows ではそのスレッドは誰にも起こされずに待ち続ける。
        let mut count = [0u8; 4];
        if let Err(fault) = abi::read_into(process, ctx.env(), base.wrapping_add(shape.lock_count()), &mut count).or_fault()? {
            return Ok(Some(Reply::Raise(access_violation(at.eip, fault))));
        }
        if !unwaited(Waiting { lock_count: u32::from_le_bytes(count), abandoned }) {
            return Err(unsupported(api, Kernel32Case::ReinitializeWaitedCriticalSection));
        }
    }
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), base, &shape.section(spin)).or_fault()? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn delete_critical_section(ctx: &mut Ctx<'_, '_, Kernel32>, (cs,): (Va,)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    const API: &str = "DeleteCriticalSection";
    let shape = Shape::of(needs::word(ctx));
    let (wake, abandoned, record) = ctx.dll().sections.get(&cs.get()).map(|section| (section.wake, section.abandoned, section.record)).ok_or(unknown(API))?;
    let mut fields = [0u8; 4];
    if let Err(fault) = abi::read_into(process, ctx.env(), cs.wrapping_add(shape.lock_count()), &mut fields).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    // 待ったまま終わったスレッドは、LockCount に数が残っても待っていない。
    if !unwaited(Waiting { lock_count: u32::from_le_bytes(fields), abandoned }) {
        return Err(unsupported(API, Kernel32Case::DeleteWaitedCriticalSection));
    }
    if let Some(address) = record {
        if let Err(fault) = unlink_record(process, ctx.env(), shape, address)? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
        ctx.dll_mut().section_records.give_back(shape, address)?;
    }
    ctx.dll_mut().sections.remove(&cs.get());
    if let Some(wake) = wake {
        ctx.env().kernel.release_object(process, wake)?;
    }
    if let Err(reply) = ctx.write_or_raise(cs, &shape.deleted())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// 記録 `address` を記録をつなぐ列から外し、0 で埋める (削除が記録を置き場へ返す前)。
#[flux_rs::spec(fn(ProcessId, &mut Env, Shape, u32) -> Result<Result<(), MemFault>, End>)]
fn unlink_record(process: ProcessId, env: &mut Env<'_>, shape: Shape, address: u32) -> Result<Result<(), MemFault>, End> {
    let links = Va::new(address).wrapping_add(shape.links());
    abi::batch(process, env, |memory| {
        let flink = memory.read_u32(links)?;
        let blink = memory.read_u32(links.wrapping_add(shape.blink()))?;
        shape.word().write(memory, Va::new(blink), flink)?;
        shape.word().write(memory, Va::new(flink).wrapping_add(shape.blink()), blink)?;
        memory.write(Va::new(address), &shape.cleared())
    })
}
