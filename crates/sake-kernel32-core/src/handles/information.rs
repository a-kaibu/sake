//! `GetHandleInformation`・`SetHandleInformation`。sake のハンドルが持つ旗は継ぐ (HANDLE_FLAG_INHERIT) だけ。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Flags, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::word::TRUE;

/// HANDLE_FLAG_INHERIT。
const FLAG_INHERIT: u32 = 1;

/// ハンドルの旗の触る所。
pub trait HandleFlags {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// ハンドルの継ぐ旗。開いていないハンドルは `None`。
    fn inherited(&self, handle: Handle) -> Option<bool>;
    /// ハンドルの継ぐ旗を置く。
    fn set_inherited(&mut self, handle: Handle, inherit: bool);
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 旗の語。
///
/// # 契約
/// - 後: 継ぐなら 1、他は 0 @kani(handle_information_flags)
const fn information(inherited: bool) -> u32 {
    if inherited { FLAG_INHERIT } else { 0 }
}

/// `GetHandleInformation(ハンドル, 旗の書き先)`。
///
/// # 契約
/// - 拒む: 開いていないハンドルは扱わない
/// - 後: 旗の語を書いて TRUE @test(set_flags_read_back) @test(sake::guests dupself::the_default_host_matches_windows)
///
/// # Errors
/// 開いていないハンドル、書けない書き先。
pub fn get_handle_information(state: &mut dyn HandleFlags, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    let inherited = state.inherited(handle).ok_or_else(|| refused(Kernel32Case::InformationOfNoHandle))?;
    state.guest().write(out, &information(inherited).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `SetHandleInformation(ハンドル, 変える旗, 値)`。
///
/// # 契約
/// - 拒む: 継ぐ旗の他を変えるのと、開いていないハンドルは扱わない
/// - 後: 変える旗に継ぐがあれば、値の通りに置いて TRUE @test(set_flags_read_back) @test(sake::guests dupself::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない旗と開いていないハンドル。
pub fn set_handle_information(state: &mut dyn HandleFlags, (handle, mask, flags): (Handle, Flags, Flags)) -> Result<Answer, Halt> {
    if mask.0 & !FLAG_INHERIT != 0 {
        return Err(refused(Kernel32Case::UnmeasuredHandleMask));
    }
    state.inherited(handle).ok_or_else(|| refused(Kernel32Case::InformationOfNoHandle))?;
    if mask.0 != 0 {
        state.set_inherited(handle, flags.0 & FLAG_INHERIT != 0);
    }
    Ok(Answer::new(TRUE))
}

#[cfg(kani)]
mod proofs {
    use super::information;

    /// 継ぐハンドルだけが最下位のビットを立て、他のビット (閉じるのを防ぐ旗など) は立てない。
    #[kani::proof]
    #[kani::unwind(1)]
    fn handle_information_flags() {
        let inherited: bool = kani::any();
        let flags = information(inherited);
        assert_eq!(flags & 1 == 1, inherited);
        assert_eq!(flags & !1, 0);
    }
}
