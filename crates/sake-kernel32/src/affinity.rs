//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`・
//! `SetThreadAffinityMask`・`SetThreadIdealProcessor`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクと望みの CPU
//! ([`Placement`]) は覚えて返すだけ。
//! 開けるプロセスは自分だけ。

use sake::win::portable::AffinityMask;
use sake::win::portable::WordOut;
use sake::win::kernel32::needs;
use sake::win::args::{AccessMask, Bool32, Number, ProcessNumber};
use sake::win::cases::Kernel32Case;
use sake::win::{Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, ThreadRef};
use crate::settings::{Held, granted};
use crate::priority::{Aimed, QUERY_ANY, SET_ANY, aimed};
use crate::whom::{Right, target_of};
use sake::end::End;
use kome::Resource;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::affinity::{MAXIMUM_PROCESSORS, Mask, PROCESSORS};

/// CPU の割り当ての関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "OpenProcess", portable open_process),
    api!(Kernel32, "GetProcessAffinityMask", portable get_process_affinity_mask),
    api!(Kernel32, "SetProcessAffinityMask", portable set_process_affinity_mask),
    api!(Kernel32, "SetThreadAffinityMask", portable set_thread_affinity_mask),
    api!(Kernel32, "SetThreadIdealProcessor", set_thread_ideal_processor),
];

/// プロセスの権利のすべて (PROCESS_ALL_ACCESS)。
pub const ALL_ACCESS: u32 = 0x001F_FFFF;

/// # 契約
/// - 拒む: PROCESS_ALL_ACCESS の外の権利と、スレッドの ID を渡されたら `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの ID (下位 2 ビットは見ない) なら (継承の指定に関わらず) 権利を覚えたハンドルを返し、最後のエラーを変えない。権利が 0 なら ERROR_ACCESS_DENIED、他の ID (0 を含む) は ERROR_INVALID_PARAMETER で NULL (guest/affinity.golden、guest/othermem.golden の handle) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, ProcessNumber)) -> Result<Reply, End>)]
fn open_process(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, id): (AccessMask, Bool32, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "OpenProcess";
    if access.0 & !ALL_ACCESS != 0 {
        return Err(unsupported(API, Kernel32Case::RightsBeyondAllAccess));
    }
    if access.0 == 0 {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let id = crate::identity::numbered(id.0);
    if needs::own_thread(ctx, id) {
        return Err(unsupported(API, Kernel32Case::ThreadId));
    }
    if id != ctx.core().pid {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let handle = ctx.parts().1.handles.insert(Object::Process(access.0)).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit.0 != 0);
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスのハンドル、レジストリのキーのハンドル、書けない出力先なら `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドル・開いたプロセス・子のプロセス (終わったものも) のハンドルなら、プロセスのマスクとシステムのマスク ([`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一つ目のマスクを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, WordOut, WordOut)) -> Result<Reply, End>)]
fn get_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, process_out, system_out): (Handle, WordOut, WordOut)) -> Result<Reply, End> {
    const API: &str = "GetProcessAffinityMask";
    let process = match target_of(ctx, API, handle.0, Right::Query)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let mask = ctx.process_affinity(process)?.value();
    abi::write_bytes(ctx.process(), ctx.env(), process_out.at(), &process_out.encoded(mask))
        .and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), system_out.at(), &system_out.encoded(PROCESSORS)))
        .or_unsupported(API, Kernel32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}

/// THREAD_SET_INFORMATION。
const SET_INFORMATION_THREAD: u32 = 0x20;

/// # 契約
/// - 拒む: レジストリのキーのハンドルなら `Unsupported`、状態の無いプロセスなら内部の不変条件の違反
/// - 後: 0 のマスクは ERROR_INVALID_PARAMETER、プロセスでないハンドルは ERROR_INVALID_HANDLE、PROCESS_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED、[`PROCESSORS`] の外のビットを含むマスクは ERROR_INVALID_PARAMETER、終わった子は ERROR_ACCESS_DENIED の順に調べて FALSE で何も変えない。他はプロセスと全てのスレッドのマスクを `mask` にして TRUE で、最後のエラーを変えない @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, AffinityMask)) -> Result<Reply, End>)]
fn set_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (Handle, AffinityMask)) -> Result<Reply, End> {
    if mask.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let process = match target_of(ctx, "SetProcessAffinityMask", handle.0, Right::Set)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let Some(mask) = u32::try_from(mask.0).ok().and_then(Mask::of) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if process != ctx.process() && ctx.process_exit_code(process)?.is_some() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.confine_process(process, mask)?;
    Ok(Reply::Return(TRUE))
}

/// ハンドル `handle` がスレッドに持つ権利。
///
/// # 契約
/// - 後: スレッドのハンドルならそれを開いた権利、他 (疑似ハンドルを含む) は全ての権利 (スレッドでないハンドルは [`aimed`] が分ける) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn access_of(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> u32 {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Thread(thread)) => thread.access,
        _ => ThreadRef::ALL_ACCESS,
    }
}

/// # 契約
/// - 拒む: 終わったスレッド、現在のプロセスの疑似ハンドル、レジストリのキーのハンドルなら `Unsupported`。スレッドの状態が無ければ内部の不変条件の違反
/// - 後: 動いているスレッド (止まっているもの・自分の疑似ハンドルを含む) に [`PROCESSORS`] の中でプロセスのマスクと重なるマスクなら、前のマスク (始めはプロセスのマスク) を返して重なる部分を覚え、最後のエラーを変えない。0・外のビットを含むマスク・プロセスのマスクと重ならないマスクは ERROR_INVALID_PARAMETER で 0 (マスクは変えない)。スレッドでないハンドルは、マスクに関わらず ERROR_INVALID_HANDLE で 0。前のマスクを問う権利 (THREAD_QUERY_INFORMATION か THREAD_QUERY_LIMITED_INFORMATION) が無ければマスクより先に、置く権利 (THREAD_SET_INFORMATION か THREAD_SET_LIMITED_INFORMATION) が無ければマスクの後に ERROR_ACCESS_DENIED で 0 (guest/affinity.golden、guest/procthr.golden の rights) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, AffinityMask)) -> Result<Reply, End>)]
fn set_thread_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (Handle, AffinityMask)) -> Result<Reply, End> {
    const API: &str = "SetThreadAffinityMask";
    let access = access_of(ctx, handle.0);
    match aimed(ctx, API, handle, 0)? {
        Aimed::Live(thread) => {
            // 前のマスクを問う権利、マスク、置く権利の順に調べる。
            if let Err(error) = granted(Held(access), QUERY_ANY) {
                return ctx.fail(error, 0);
            }
            let id = needs::id_of(ctx, thread)?;
            let whole = needs::records(ctx).fresh().mask();
            let Some(mask) = u32::try_from(mask.0).ok().and_then(Mask::of).and_then(|mask| mask.shared(whole)) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
            if let Err(error) = granted(Held(access), SET_ANY) {
                return ctx.fail(error, 0);
            }
            let placement = needs::records_mut(ctx).placement(id).ok_or(state("動いているスレッドに記録が無い"))?;
            Ok(Reply::Return(placement.confine(mask).value()))
        }
        Aimed::Exited => Err(unsupported(API, Kernel32Case::EndedThread)),
        Aimed::Forbidden => ctx.fail(WinError::ACCESS_DENIED, 0),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

/// # 契約
/// - 拒む: レジストリのキーか子のプロセスのスレッドのハンドルなら `Unsupported`。スレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッド (止まっているもの・終わったもの・自分の疑似ハンドルを含む) なら、前の望みの CPU を返して最後のエラーを変えない。割り当てのマスクの中の番号なら覚え、他の 64 までの番号は問うだけ。64 を超える番号は、ハンドルに関わらず ERROR_INVALID_PARAMETER で 0xFFFFFFFF。スレッドでないハンドル (現在のプロセスの疑似ハンドルを含む) は ERROR_INVALID_HANDLE、THREAD_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/idealproc.golden、guest/procthr.golden の rights) @test(sake::guests idealproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number)) -> Result<Reply, End>)]
fn set_thread_ideal_processor(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, processor): (Handle, Number)) -> Result<Reply, End> {
    const API: &str = "SetThreadIdealProcessor";
    if processor.0 > MAXIMUM_PROCESSORS {
        return ctx.fail(WinError::INVALID_PARAMETER, u32::MAX);
    }
    let id = if handle.0 == CURRENT_THREAD {
        let thread = ctx.thread();
        needs::id_of(ctx, thread)?
    } else {
        match ctx.core().handles.get(handle) {
            Some(Object::Thread(thread)) => match granted(Held(thread.access), SET_INFORMATION_THREAD) {
                Ok(()) => thread.id,
                Err(error) => return ctx.fail(error, u32::MAX),
            },
            Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
            Some(Object::ChildThread(_)) => return Err(unsupported(API, Kernel32Case::ChildThreadHandle)),
            Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_)) | None => {
                return ctx.fail(WinError::INVALID_HANDLE, u32::MAX);
            }
        }
    };
    let placement = needs::records_mut(ctx).placement(id).ok_or(state("スレッドのハンドルに記録が無い"))?;
    match placement.prefer(processor.0) {
        Some(previous) => Ok(Reply::Return(previous)),
        None => ctx.fail(WinError::INVALID_PARAMETER, u32::MAX),
    }
}
