//! 読み込まれているモジュールの一覧 (psapi の `EnumProcessModules`)。
//!
//! Windows 実機 (808、guest/procmods.golden) で測った: 入れ物が足りなくても TRUE で、要る大きさはいつも全ての分。入れ物には収まる
//! だけのハンドルを丸ごと書き、端数には触らない。成功は最後のエラーを変えない。NULL のプロセスは ERROR_INVALID_HANDLE。
//! 先頭は実行ファイル、ntdll、kernel32 で、残りの並びは実機でも走らせるたびに変わる。

use sake_core::end::Broken;
use sake_num::{host_len, len32};
use sake_winapi::args::{Capacity, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Room, listing};
use crate::cases::Kernel32Case;
use crate::thread::access::CURRENT_PROCESS;
use crate::word::{FALSE, TRUE};

#[cfg(test)]
mod tests;

/// モジュールの一覧の触る所。
pub trait Modules {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// プロセスに読み込まれているモジュールの基底。先頭は実行ファイル。
    ///
    /// # Errors
    /// 読み込まれているモジュールの集まりを測っていないとき、ページを置けないとき。
    fn bases(&mut self) -> Result<Vec<u32>, Halt>;
}

/// `EnumProcessModules(プロセス, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルと NULL の他のプロセス、書けない受け取り先 (どちらも Windows で測っていない)、[`Modules::bases`] の拒むもの
/// - 後: NULL は ERROR_INVALID_HANDLE で FALSE。他は収まるだけの基底と、全ての分の大きさを書いて TRUE @test(whole_handles_fill_the_room) @test(sake::guests procmods::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn enum_process_modules(state: &mut dyn Modules, (process, out, size, needed): (Handle, WordOut, Capacity, Va)) -> Result<Answer, Halt> {
    if process.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if process != CURRENT_PROCESS {
        return Err(Halt::Refused(Kernel32Case::OtherProcessModules.into()));
    }
    let bases = state.bases()?;
    let many = len32(bases.len()).ok_or(Halt::Broken(Broken::State("モジュールの数が 32 ビットを超える")))?;
    let listing = listing(Room(size.0), many, out.width());
    let mut bytes = Vec::new();
    for base in bases.into_iter().take(host_len(listing.kept)) {
        bytes.extend_from_slice(&out.encoded(base));
    }
    let mut guest = state.guest();
    refuse_fault(guest.write(out.at(), &bytes), Kernel32Case::UnreadableWritableMemory)?;
    refuse_fault(guest.write_words(needed, &[listing.needed]), Kernel32Case::UnreadableWritableMemory)?;
    Ok(Answer::new(TRUE))
}
