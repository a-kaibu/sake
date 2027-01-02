//! 他のプロセスのメモリとページを留める関数の入口。
//!
//! kernel32 の VirtualAllocEx・VirtualFreeEx・VirtualProtectEx・VirtualQueryEx・ReadProcessMemory・WriteProcessMemory・
//! Toolhelp32ReadProcessMemory と VirtualLock・VirtualUnlock。
//!
//! 読み書きは [`super::CHUNK`] バイトずつ進む。一まとまりの写し元のどこかが読めなければそのまとまりは何も写さず、写す先に
//! 書けない所があればそこまで写す。どちらも途中で止まれば ERROR_PARTIAL_COPY (guest/othermem.golden の large)。
//! WriteProcessMemory は書く前に始めのページの権限を見て、実行のページなら書く間だけ書けるようにする。

use sake_winapi::args::Protection;
use sake_winapi::portable::ByteSize;
use sake_geom::Span;
use sake_winapi::args::{DataLength, Handle, ProcessNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{OrFault, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Pair, Progress, Writing, arranged, can_query, chunk_left, writing};
use crate::cases::Kernel32Case;
use crate::counts::{InPage, Remaining};
use crate::handles::Object;
use crate::memory::regions::{At as Offset, Region};
use crate::memory::space::entry::VirtualMemory;
use crate::memory::space::query::Look;
use crate::sessions::{REGISTRY_PROCESS, SYSTEM_PROCESS};
use crate::thread::access::{Held, granted, own_access};

mod ranges;
#[cfg(test)]
pub(crate) mod tests;

pub use ranges::{virtual_alloc_ex, virtual_free_ex, virtual_lock, virtual_protect_ex, virtual_query_ex, virtual_unlock};

/// プロセスのハンドルの権利 (PROCESS_VM_OPERATION・PROCESS_VM_READ・PROCESS_VM_WRITE)。
const OPERATION: u32 = 0x08;
const READ: u32 = 0x10;
const WRITE: u32 = 0x20;
/// PAGE_EXECUTE_READWRITE
const EXECUTE_READWRITE: u32 = 0x40;

/// 他のプロセスのメモリの関数の触る所。
pub trait OtherMemory: VirtualMemory {
    /// ハンドルの指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 呼んだプロセスの番号。
    fn own_pid(&self) -> u32;

    /// 番号 `pid` のプロセスが動いているか。
    fn runs(&self, pid: u32) -> bool;

    /// `at` のページの見え方 (触れない)。
    ///
    /// # Errors
    /// 測っていない権限と内部の障害。
    fn look(&mut self, at: u32) -> Result<Look, Halt>;

    /// `at` から `len` バイトのページが全て読めるか (触れない)。
    ///
    /// # Errors
    /// 測っていない権限と内部の障害。
    fn readable(&mut self, pages: Span<u32>) -> Result<bool, Halt>;

    /// `at` から `len` バイトを、プログラムが読むのと同じに読む。
    ///
    /// # Errors
    /// 読めなければ [`Halt::Fault`]。
    fn probe(&mut self, at: Va, len: u32) -> Result<(), Halt>;

    /// `at` から `len` バイトのページを留める (`hold`) か、留めるのをやめる。できなければ何も変えずに偽。
    fn hold_pages(&mut self, pages: Span<u32>, hold: bool) -> bool;
}

/// ハンドルの権利。
fn access(state: &dyn OtherMemory, handle: Handle) -> Result<Result<Held, WinError>, Halt> {
    own_access(handle, state.object(handle)).map_err(|case| Halt::Refused(case.into()))
}

/// ハンドルが `right` の権利で指す、自分のプロセス。
fn own(state: &dyn OtherMemory, handle: Handle, right: u32) -> Result<Result<(), WinError>, Halt> {
    Ok(access(state, handle)?.and_then(|held| granted(held, right)))
}

/// 権利 `access` のハンドルでページの権限を問えるか。
///
/// # 契約
/// - 拒む: 問う権利が無く、PROCESS_VM_OPERATION と PROCESS_VM_WRITE が揃ってもいなければ ERROR_ACCESS_DENIED @test(a_process_is_asked_only_with_the_right)
/// - 後: 他は権利をそのまま返す (guest/othermem.golden の handle access) @test(sake::guests othermem::the_default_host_matches_windows)
const fn queried(held: Held) -> Result<Held, WinError> {
    if can_query(held.0) { Ok(held) } else { Err(WinError::ACCESS_DENIED) }
}

/// `from` から `to` へ `size` バイトを写し、写せた数を返す。
///
/// 写す先が写し元の後ろに重なれば、一まとまりの中では写したばかりの内容がまた写される ([`super::smeared`]、
/// guest/othermem.golden の large overlap=0x00000000)。[`super::SMALL`] より短い一まとまりは、全て読んでから書く。
///
/// # 契約
/// - 拒む: ページの見え方を読めなければ止まる
/// - 後: [`super::CHUNK`] ごとに、写し元が全て読めれば写す。読めない所のあるまとまりの前か、書けない所の前で止まる @test(a_copy_moves_what_it_can) @test(sake::guests pagemarks::the_default_host_matches_windows)
fn transfer(state: &mut dyn OtherMemory, from: u32, to: u32, size: u32) -> Result<u32, Halt> {
    let mut done = 0u32;
    while done < size {
        let chunk = chunk_left(Progress { size, done });
        let (Some(source), Some(target)) = (Region { base: from, len: done }.end(), Region { base: to, len: done }.end()) else { return Ok(done) };
        if !state.readable(Span { start: source, len: chunk })? {
            return Ok(done);
        }
        let copied = write_pages(state, Pair { from: source, to: target }, chunk)?;
        done = Offset { base: done, offset: copied }.address();
        if copied != chunk {
            return Ok(done);
        }
    }
    Ok(done)
}

/// 読める写し元の一まとまりの `len` バイトを、ページごとに写す先へ書き、書けた数を返す。
///
/// # 契約
/// - 拒む: メモリの操作の失敗
/// - 後: 書けない所の前までを書いた @test(a_copy_moves_what_it_can)
fn write_pages(state: &mut dyn OtherMemory, Pair { from, to }: Pair, len: u32) -> Result<u32, Halt> {
    let Ok(bytes) = state.guest().read_vec(Va::new(from), sake_mem::guest::host_len(len)).or_fault()? else { return Ok(0) };
    let bytes = arranged(bytes, Pair { from, to });
    let mut done = 0u32;
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        let Some(target) = Region { base: to, len: done }.end() else { return Ok(done) };
        let part = Remaining { total: len, done }.left().min(InPage(target).rest());
        let (now, later) = rest.split_at(sake_mem::guest::host_len(part).min(rest.len()));
        if state.guest().write(Va::new(target), now).or_fault()?.is_err() {
            return Ok(done);
        }
        done = Offset { base: done, offset: part }.address();
        rest = later;
    }
    Ok(done)
}

/// 写した数を `count` (NULL なら書かない) へ書いて答える。
///
/// # 契約
/// - 後: `count` に `done` を書き、`outcome` が `Ok` なら TRUE、そうでなければ最後のエラーを付けて FALSE。`count` に書けなければアクセス違反 (guest/rawptrk.golden の count) @test(a_copy_moves_what_it_can) @test(sake::guests rawptrk::the_default_host_matches_windows)
fn counted(state: &mut dyn OtherMemory, count: Va, done: u32, outcome: Result<(), WinError>) -> Result<Answer, Halt> {
    if count.get() != 0 {
        state.guest().write(count, &done.to_le_bytes())?;
    }
    Ok(match outcome {
        Ok(()) => Answer::new(TRUE),
        Err(error) => Answer::fail(error, FALSE),
    })
}

/// 頼まれた `size` のうち `done` を写した結末。
const fn whole(done: u32, size: u32) -> Result<(), WinError> {
    if done == size { Ok(()) } else { Err(WinError::PARTIAL_COPY) }
}

/// `ReadProcessMemory(プロセス, 読む所, 書く先, 大きさ, 読んだ数)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルと、写す途中の失敗
/// - 後: 読めた分を写して数を書き、全て読めれば TRUE。途中で止まれば ERROR_PARTIAL_COPY、ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_READ が無ければ ERROR_ACCESS_DENIED で、数は 0 @test(a_copy_moves_what_it_can) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn read_process_memory(state: &mut dyn OtherMemory, (process, from, to, size, count): (Handle, Va, Va, DataLength, Va)) -> Result<Answer, Halt> {
    if let Err(error) = own(state, process, READ)? {
        return counted(state, count, 0, Err(error));
    }
    let done = transfer(state, from.get(), to.get(), size.0)?;
    counted(state, count, done, whole(done, size.0))
}

/// `Toolhelp32ReadProcessMemory(プロセスの番号, 読む所, 書く先, 大きさ, 読んだ数)`。
///
/// ハンドルでなく番号で指す ReadProcessMemory。番号 0 も開けない番号と同じに断る (guest/procmisc.golden の current)。
///
/// # 契約
/// - 拒む: 他のプロセスと System・Registry の番号は扱わない使い方
/// - 後: 自分の番号なら ReadProcessMemory と同じ (全て読めれば TRUE、途中で止まれば ERROR_PARTIAL_COPY)。無い番号は ERROR_INVALID_PARAMETER で FALSE、数の受け取り先には触れない @test(a_number_names_only_this_process) @test(sake::guests procmisc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn toolhelp_read_process_memory(state: &mut dyn OtherMemory, (process, from, to, size, count): (ProcessNumber, Va, Va, DataLength, Va)) -> Result<Answer, Halt> {
    if process.0 != state.own_pid() {
        if matches!(process.0, SYSTEM_PROCESS | REGISTRY_PROCESS) || state.runs(process.0) {
            return Err(Halt::Refused(Kernel32Case::OtherProcessMemory.into()));
        }
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let done = transfer(state, from.get(), to.get(), size.0)?;
    counted(state, count, done, whole(done, size.0))
}

/// `WriteProcessMemory(プロセス, 書く先, 読む所, 大きさ, 書いた数)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドル、権限を変えられない確保の実行のページ、写す途中の失敗
/// - 後: 始めのページの権限で決まる [`writing`]。書けた分を写して数を書き、全て書ければ TRUE、途中で止まれば ERROR_PARTIAL_COPY ([`Writing::Opened`] なら途中で止まっても TRUE。guest/pagemarks.golden の across)。ハンドルが違えば ERROR_INVALID_HANDLE、ページの権限を問えないハンドルは ERROR_ACCESS_DENIED、始めのページに書けなければ ERROR_NOACCESS (利用者の範囲の外なら ERROR_INVALID_PARAMETER) で、数の受け取り先には触れない。PROCESS_VM_WRITE が無ければ数を 0 にして ERROR_ACCESS_DENIED @test(a_write_follows_the_first_page) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn write_process_memory(state: &mut dyn OtherMemory, (process, to, from, size, count): (Handle, Va, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let held = match access(state, process)?.and_then(queried) {
        Ok(held) => held,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let (protect, end) = match state.look(to.get())? {
        Look::Page { protect, end } => (protect, end),
        Look::Empty => return Ok(Answer::fail(WinError::UNWRITABLE_PAGE, FALSE)),
        Look::Outside => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
    };
    let way = writing(protect);
    if way == Writing::Refused {
        return Ok(Answer::fail(WinError::UNWRITABLE_PAGE, FALSE));
    }
    if way != Writing::Plain && let Err(error) = granted(held, OPERATION) {
        return Ok(Answer::fail(error, FALSE));
    }
    if let Err(error) = granted(held, WRITE) {
        return counted(state, count, 0, Err(error));
    }
    let done = match way {
        Writing::Refused | Writing::Skipped => return counted(state, count, 0, Ok(())),
        Writing::Plain => transfer(state, from.get(), to.get(), size.0)?,
        Writing::Opened => {
            let len = ByteSize(size.0.max(1).min(Offset { base: end, offset: to.get() }.back()));
            let old = match state.protect(to, len, Protection(EXECUTE_READWRITE))? {
                Ok(old) => old,
                Err((error, _)) => return Ok(Answer::fail(error, FALSE)),
            };
            let done = transfer(state, from.get(), to.get(), size.0)?;
            if let Err((error, _)) = state.protect(to, len, Protection(old))? {
                return Ok(Answer::fail(error, FALSE));
            }
            return counted(state, count, done, Ok(()));
        }
    };
    counted(state, count, done, whole(done, size.0))
}
