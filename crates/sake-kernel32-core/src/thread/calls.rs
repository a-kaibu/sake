//! プロセスとスレッドの番号・番号から開くハンドル・スレッドの優先度と CPU の割り当て (kernel32 の `GetProcessId`・
//! `GetThreadId`・`OpenThread`・`OpenProcess`・`SetThreadPriority`・`GetThreadPriority`・`SetThreadAffinityMask`・
//! `SetThreadIdealProcessor`)。
//!
//! 測った規則 (guest/procthr.golden の ids と ended): 番号を問うには問う権利のどちらかが要る。開いたハンドルは求めた
//! 権利だけを持つ。終わったスレッドも、ハンドルが残る間は番号から開ける。
//!
//! sake のスレッドの進め方は優先度と割り当てで変わらないので、どちらも覚えて返すだけ。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

pub mod creating;
pub mod describing;
pub mod ending;
pub mod failfast;
pub mod grouped;
pub mod placing;
pub mod processes;
pub mod queueing;
pub mod registers;
pub mod running;

use kome::{ObjectId, Resource, ThreadId};
use sake_core::end::Broken;
use sake_winapi::args::{AccessMask, Bool32, Handle, ProcessNumber, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::handles::{Object, ThreadRef};
use crate::thread::access::{Asking, Held, QUERY_ANY, granted, own_access, thread_id};
use crate::thread::frames::Clear;
use crate::thread::records::Records;
use crate::thread::settings::calls::QUERY_ANY as PROCESS_QUERY_ANY;

/// プロセスの権利のすべて (PROCESS_ALL_ACCESS)。
pub const ALL_ACCESS: u32 = 0x001F_FFFF;

/// 番号とハンドルの関数の触る所。
pub trait Roster {
    /// 呼んだプロセスの番号。
    fn pid(&self) -> u32;

    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 呼んだスレッドの番号。
    ///
    /// # Errors
    /// 呼んだスレッドの状態が無い内部の障害。
    fn caller(&self) -> Result<u32, Halt>;

    /// スレッドの記録。
    fn records(&mut self) -> &mut Records<ThreadId, ObjectId>;

    /// 番号 `id` が、このプロセスの終わっていないスレッドか。
    fn own_thread(&self, id: u32) -> bool;

    /// 番号 `id` が、他の終わっていないプロセスのスレッドか。
    fn foreign_thread(&self, id: u32) -> bool;

    /// `object` を指す新しいハンドル。ハンドルが尽きれば `None`。
    fn insert(&mut self, object: Object) -> Option<Handle>;

    /// ハンドル `handle` を子に渡すかを決める。
    fn set_inherited(&mut self, handle: Handle, inherited: bool);
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 無いはずの記録。
const fn lost(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 渡された番号 `id` が指すプロセスかスレッドの番号。
///
/// # 契約
/// - 後: `id` の下位 2 ビットを 0 にした 4 の倍数 @kani(ids_are_multiples_of_four) @test(ids_drop_the_low_bits)
#[must_use]
pub const fn numbered(id: u32) -> u32 {
    Clear { flags: id, mask: 3 }.apply()
}

/// `GetProcessId(プロセス)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは扱わない使い方
/// - 後: 自分のプロセスの番号で、最後のエラーは変えない。使えないハンドルと問う権利の無いハンドルはそのエラーで 0 @test(a_query_needs_its_right) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_id(state: &dyn Roster, (process,): (Handle,)) -> Result<Answer, Halt> {
    let held = own_access(process, state.object(process)).map_err(refused)?;
    Ok(match held.and_then(|held| granted(held, PROCESS_QUERY_ANY)) {
        Ok(()) => Answer::new(state.pid()),
        Err(error) => Answer::fail(error, 0),
    })
}

/// `GetThreadId(スレッド)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは扱わない使い方
/// - 後: スレッドの番号 (終わっていても) で、最後のエラーは変えない。使えないハンドルはそのエラーで 0 @test(a_query_needs_its_right) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_id(state: &dyn Roster, (thread,): (Handle,)) -> Result<Answer, Halt> {
    let asking = Asking { caller: state.caller()?, right: QUERY_ANY };
    Ok(match thread_id(thread, state.object(thread), asking).map_err(refused)? {
        Ok(id) => Answer::new(id),
        Err(error) => Answer::fail(error, 0),
    })
}

/// `OpenThread(権利, 継承, 番号)`。
///
/// # 契約
/// - 拒む: THREAD_ALL_ACCESS の外の権利と、他のプロセスのスレッドの番号は扱わない使い方。ハンドルが尽きれば資源の上限
/// - 後: 記録のあるスレッドの番号 (下位 2 ビットは見ない) なら、求めた権利のハンドルを返し、最後のエラーを変えない。権利が 0 なら ERROR_ACCESS_DENIED、他の番号は ERROR_INVALID_PARAMETER で NULL @test(opening_keeps_the_asked_rights) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn open_thread(state: &mut dyn Roster, (access, _inherit, id): (AccessMask, Bool32, ThreadNumber)) -> Result<Answer, Halt> {
    if access.0 & !ThreadRef::ALL_ACCESS != 0 {
        return Err(refused(Kernel32Case::RightsBeyondAllAccess));
    }
    if access.0 == 0 {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
    }
    let id = numbered(id.0);
    if state.records().exit(id).is_none() {
        if state.foreign_thread(id) {
            return Err(refused(Kernel32Case::ThreadId));
        }
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let handle = state.insert(Object::Thread(ThreadRef { id, access: access.0 })).ok_or(Halt::Exhausted(Resource::HostMemory))?;
    state.records().open_handle(id).ok_or(lost("開いたスレッドの記録が無い"))?;
    Ok(Answer::new(handle.0))
}

/// `OpenProcess(権利, 継承, 番号)`。開けるプロセスは自分だけ。
///
/// # 契約
/// - 拒む: PROCESS_ALL_ACCESS の外の権利と、スレッドの番号は扱わない使い方。ハンドルが尽きれば資源の上限
/// - 後: 自分のプロセスの番号 (下位 2 ビットは見ない) なら権利と継承を覚えたハンドルを返し、最後のエラーを変えない。権利が 0 なら ERROR_ACCESS_DENIED、他の番号 (0 を含む) は ERROR_INVALID_PARAMETER で NULL (guest/affinity.golden、guest/othermem.golden の handle) @test(opening_keeps_the_asked_rights) @test(sake::translated guest::affinity::the_translated_run_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn open_process(state: &mut dyn Roster, (access, inherit, id): (AccessMask, Bool32, ProcessNumber)) -> Result<Answer, Halt> {
    if access.0 & !ALL_ACCESS != 0 {
        return Err(refused(Kernel32Case::RightsBeyondAllAccess));
    }
    if access.0 == 0 {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
    }
    let id = numbered(id.0);
    if state.own_thread(id) {
        return Err(refused(Kernel32Case::ThreadId));
    }
    if id != state.pid() {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let handle = state.insert(Object::Process(access.0)).ok_or(Halt::Exhausted(Resource::HostMemory))?;
    state.set_inherited(handle, inherit.0 != 0);
    Ok(Answer::new(handle.0))
}

/// ハンドル `handle` がスレッドに持つ権利 (スレッドのハンドルでなければ全ての権利)。
const fn access_of(object: Option<Object>) -> Held {
    match object {
        Some(Object::Thread(thread)) => Held(thread.access),
        _ => Held(ThreadRef::ALL_ACCESS),
    }
}
