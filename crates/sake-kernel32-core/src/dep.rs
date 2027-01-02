//! DEP の方針の関数 (GetProcessDEPPolicy・SetProcessDEPPolicy)。
//!
//! Windows 実機 (guest/region.golden) の、IMAGE_DLLCHARACTERISTICS_NX_COMPAT の印のある 32 ビットのプロセスは DEP が
//! 恒久に有効: 聞けば旗 3 と恒久の真、有効にも無効にもできず ERROR_ACCESS_DENIED、ATL の旗だけと知らない旗は
//! ERROR_INVALID_PARAMETER。印の無いプロセスは測っていないので扱わない。

use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;

#[cfg(test)]
mod tests;

/// 今のプロセスを指す疑似ハンドル。
const CURRENT_PROCESS: u32 = u32::MAX;
/// IMAGE_DLLCHARACTERISTICS_NX_COMPAT。
const NX_COMPAT: u32 = 0x100;
/// MS-DOS の見出しの中の、PE の見出しの位置。
const PE_AT: u32 = 0x3C;
/// PE の見出しから DllCharacteristics を含む 4 バイトまで (印と COFF の見出し 24 と、任意の見出しの 68。上の 16 ビット)。
const CHARACTERISTICS_AT: u32 = 24 + 68;
/// PROCESS_DEP_ENABLE | PROCESS_DEP_DISABLE_ATL_THUNK_EMULATION。
const PERMANENT_FLAGS: u32 = 3;

/// DEP の方針の関数の借りる状態。
pub struct Protected<'a> {
    /// 実行ファイルの像の番地。
    pub image: u32,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 実行ファイルに NX_COMPAT の印が無ければ止める。
fn require_nx(state: &mut Protected<'_>) -> Result<(), Halt> {
    let [header] = state.guest.words(Va::new(state.image.wrapping_add(PE_AT)))?;
    let [word] = state.guest.words(Va::new(state.image.wrapping_add(header).wrapping_add(CHARACTERISTICS_AT)))?;
    if (word >> 16) & NX_COMPAT == 0 {
        return Err(refused(Kernel32Case::DepWithoutNxCompat));
    }
    Ok(())
}

/// `GetProcessDEPPolicy(プロセス, 旗, 恒久)`。
///
/// # 契約
/// - 拒む: 今のプロセスでないハンドルと、NX_COMPAT の印の無い実行ファイルは扱わない場合。書けなければ access violation
/// - 後: 旗 3 と恒久の真を書いて 1 @test(a_marked_image_is_always_protected) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_process_dep_policy(mut state: Protected<'_>, (process, flags, permanent): (Handle, Va, Va)) -> Result<Answer, Halt> {
    if process.0 != CURRENT_PROCESS {
        return Err(refused(Kernel32Case::DepOtherProcess));
    }
    require_nx(&mut state)?;
    state.guest.write(flags, &PERMANENT_FLAGS.to_le_bytes())?;
    state.guest.write(permanent, &1_u32.to_le_bytes())?;
    Ok(Answer::new(1))
}

/// `SetProcessDEPPolicy(旗)`。
///
/// # 契約
/// - 拒む: NX_COMPAT の印の無い実行ファイルは扱わない場合
/// - 後: 旗 0・1・3 は ERROR_ACCESS_DENIED、他は ERROR_INVALID_PARAMETER で 0 @test(a_marked_image_is_always_protected) @test(sake::guests region::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_process_dep_policy(mut state: Protected<'_>, (flags,): (Flags,)) -> Result<Answer, Halt> {
    require_nx(&mut state)?;
    let error = if matches!(flags.0, 0 | 1 | 3) { WinError::ACCESS_DENIED } else { WinError::INVALID_PARAMETER };
    Ok(Answer::fail(error, 0))
}
