//! `GetProcessMemoryInfo` (psapi) と `K32GetProcessMemoryInfo` (kernel32)。二つは同じ処理である。
//!
//! Windows 実機 (guest/procmem.golden) で測った: 長さが初めの版より短ければハンドルを見る前に ERROR_INSUFFICIENT_BUFFER、疑似ハンドルでも
//! QUERY_INFORMATION か QUERY_LIMITED_INFORMATION で開いたハンドルでもよく、プロセスでなければ ERROR_INVALID_HANDLE、
//! どちらの権利も無ければ ERROR_ACCESS_DENIED。量は機械で違うので、比べるのは確保して触る前後の大小。

use sake_winapi::args::{Capacity, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::MemoryCountersOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Usage, bytes, versions};
use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::thread::access::{granted, own_access};
use crate::word::{FALSE, TRUE};

#[cfg(test)]
mod tests;

/// PROCESS_QUERY_INFORMATION と PROCESS_QUERY_LIMITED_INFORMATION。
const QUERY: u32 = 0x1400;
/// ERROR_INSUFFICIENT_BUFFER
const INSUFFICIENT: WinError = WinError::code::<122>();

/// メモリの量の問いの触る所。
pub trait Counting {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// ハンドルの指すもの。開いていないハンドルは `None`。
    fn object(&self, handle: Handle) -> Option<Object>;
    /// プロセスが実体を対応づけているバイト数。
    ///
    /// # Errors
    /// kome の失敗。
    fn mapped(&mut self) -> Result<u64, Halt>;
    /// 今の量からは分からない、使ったメモリの覚え。
    fn usage(&self) -> Usage;
}

/// `GetProcessMemoryInfo(プロセス, 受け取り先, 長さ)`。
///
/// # 契約
/// - 拒む: 短くない入れ物の、子のプロセス・デスクトップ・ウィンドウステーションのハンドル、書けない受け取り先
/// - 後: 長さに収まる一番新しい版を書いて TRUE。失敗は最後のエラーを置いて FALSE @test(the_first_reason_to_fail_wins) @test(sake::guests procmem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_memory_info(state: &mut dyn Counting, (process, out, size): (Handle, MemoryCountersOut, Capacity)) -> Result<Answer, Halt> {
    let [smallest, ..] = versions(out.width());
    if usize::try_from(size.0).is_ok_and(|size| size < smallest) {
        return Ok(Answer::fail(INSUFFICIENT, FALSE));
    }
    let access = own_access(process, state.object(process)).map_err(|case| Halt::Refused(case.into()))?;
    if let Err(error) = access.and_then(|held| granted(held, QUERY)) {
        return Ok(Answer::fail(error, FALSE));
    }
    let current = state.mapped()?;
    let Some(record) = bytes(state.usage().counters(current), out.width(), size.0) else { return Ok(Answer::fail(INSUFFICIENT, FALSE)) };
    refuse_fault(state.guest().write(out.at(), &record), Kernel32Case::UnreadableWritableMemory)?;
    Ok(Answer::new(TRUE))
}
