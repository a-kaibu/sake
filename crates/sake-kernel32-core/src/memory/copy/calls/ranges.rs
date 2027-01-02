//! 範囲を渡す関数: VirtualAllocEx などの他のプロセス版と、ページを留める VirtualLock・VirtualUnlock。

use sake_geom::Span;
use sake_winapi::args::{DataLength, Handle, Number, Protection};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{OrFault, Va};
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{OPERATION, OtherMemory, access, own, queried};
use crate::memory::space::entry::{virtual_alloc, virtual_free, virtual_protect, virtual_query};
use crate::memory::space::query::BasicInfo;

/// `VirtualAllocEx(プロセス, 番地, 大きさ, 種類, 権限)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`virtual_alloc`] の拒むもの
/// - 後: ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で 0。他は VirtualAlloc と同じ @test(a_process_is_asked_only_with_the_right) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_alloc_ex(state: &mut dyn OtherMemory, (process, addr, size, kind, protect): (Handle, Va, DataLength, Number, Protection)) -> Result<Answer, Halt> {
    match own(state, process, OPERATION)? {
        Ok(()) => virtual_alloc(state, (addr, ByteSize(size.0), kind, protect)),
        Err(error) => Ok(Answer::fail(error, 0)),
    }
}

/// `VirtualFreeEx(プロセス, 番地, 大きさ, 種類)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`virtual_free`] の拒むもの
/// - 後: ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で FALSE。他は VirtualFree と同じ @test(a_process_is_asked_only_with_the_right)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_free_ex(state: &mut dyn OtherMemory, (process, addr, size, kind): (Handle, Va, DataLength, Number)) -> Result<Answer, Halt> {
    match own(state, process, OPERATION)? {
        Ok(()) => virtual_free(state, (addr, ByteSize(size.0), kind)),
        Err(error) => Ok(Answer::fail(error, FALSE)),
    }
}

/// `VirtualProtectEx(プロセス, 番地, 大きさ, 権限, 前の権限の受け取り先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`virtual_protect`] の拒むもの
/// - 後: ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で、受け取り先に 0 を書いて FALSE (書けなければ ERROR_NOACCESS)。他は VirtualProtect と同じ @test(a_process_is_asked_only_with_the_right) @test(sake::guests rawptrk::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_protect_ex(state: &mut dyn OtherMemory, (process, addr, size, protect, old): (Handle, Va, DataLength, Protection, Va)) -> Result<Answer, Halt> {
    let Err(error) = own(state, process, OPERATION)? else { return virtual_protect(state, (addr, ByteSize(size.0), protect, old)) };
    if let Err(fault) = state.guest().write(old, &0u32.to_le_bytes()).or_fault()? {
        return Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE));
    }
    Ok(Answer::fail(error, FALSE))
}

/// `VirtualQueryEx(プロセス, 番地, 受け取り先, 長さ)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`virtual_query`] の拒むもの
/// - 後: 長さが構造体より短ければ ERROR_BAD_LENGTH、ハンドルが違えば ERROR_INVALID_HANDLE、ページの権限を問えないハンドルは ERROR_ACCESS_DENIED で 0。他は VirtualQuery と同じ @test(a_process_is_asked_only_with_the_right) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_query_ex(state: &mut dyn OtherMemory, (process, addr, info, length): (Handle, Va, Va, DataLength)) -> Result<Answer, Halt> {
    match access(state, process)?.and_then(queried) {
        Err(error) if length.0 >= BasicInfo::LEN => Ok(Answer::fail(error, 0)),
        Ok(_) | Err(_) => virtual_query(state, (addr, info, length)),
    }
}

/// `VirtualLock(番地, 大きさ)`。
///
/// # 契約
/// - 拒む: メモリの操作の失敗
/// - 後: 範囲のページを全て読んでから留めて TRUE。大きさ 0 は ERROR_INVALID_PARAMETER、確定していないか触れないページがあれば ERROR_NOACCESS、一度に留められる数を超えれば ERROR_WORKING_SET_QUOTA で、何も留めずに FALSE。見張りのページは読んだ所で例外になる @test(pages_are_held_only_after_they_are_read) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn virtual_lock(state: &mut dyn OtherMemory, (addr, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if size.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if let Err(fault) = state.probe(addr, size.0).or_fault()? {
        return Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE));
    }
    Ok(if state.hold_pages(Span { start: addr.get(), len: size.0 }, true) { Answer::new(TRUE) } else { Answer::fail(WinError::WORKING_SET_QUOTA, FALSE) })
}

/// `VirtualUnlock(番地, 大きさ)`。
///
/// # 契約
/// - 後: 範囲のページが全て留めてあれば留めるのをやめて TRUE。大きさ 0 は ERROR_INVALID_PARAMETER、留めていないページがあれば ERROR_NOT_LOCKED で、何も変えずに FALSE @test(pages_are_held_only_after_they_are_read) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn virtual_unlock(state: &mut dyn OtherMemory, (addr, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if size.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    Ok(if state.hold_pages(Span { start: addr.get(), len: size.0 }, false) { Answer::new(TRUE) } else { Answer::fail(WinError::NOT_LOCKED, FALSE) })
}
