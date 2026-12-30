//! Windows の種類を答える `IsOS` (序数 437)。
//!
//! 答えは日本語版 Windows 11 Home の実機 (guest/shlmisc.ja-golden)。sake の GetVersionEx も同じ機械の値を答える。

use sake_save::Save;
use sake_winapi::dllversion::{self, DllVersion};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// ERROR_IO_PENDING (種類 0x1C が、ドメインを問う RPC の後に残す)。
const ERROR_IO_PENDING: WinError = WinError::code::<997>();

/// 一度だけの準備をする種類を、既に問うたか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Asked {
    /// 種類 0x0E (OS_FASTUSERSWITCHING)。
    switching: bool,
    /// 種類 0x1C (OS_DOMAINMEMBER)。
    domain: bool,
}

/// OS_WOW6432: 64 ビットの Windows の上の 32 ビットのプロセスか。
const WOW6432: u32 = 0x1E;

/// IsOS が借りるもの。
pub struct Caller<'a> {
    /// 前に問うた種類。
    pub asked: &'a mut Asked,
    /// 呼んだプロセスの番地の幅。
    pub word: Word,
}

/// 種類 `kind` の IsOS の答えと、変える最後のエラー (`asked` は前に問うた種類)。
const fn os_answer(kind: u32, asked: Asked, word: Word) -> (bool, Option<WinError>) {
    let holds = match kind {
        WOW6432 => matches!(word, Word::Narrow),
        _ => matches!(kind, 0x01 | 0x03 | 0x04 | 0x07 | 0x12 | 0x13 | 0x14 | 0x19 | 0x1A | 0x25 | 0x28 | 0x29 | 0x2B),
    };
    let error = match kind {
        0x0E if !asked.switching => Some(WinError::SUCCESS),
        0x1C if !asked.domain => Some(ERROR_IO_PENDING),
        0x23 => Some(WinError::FILE_NOT_FOUND),
        _ => None,
    };
    (holds, error)
}

/// `IsOS(種類)`。
///
/// # 契約
/// - 後: Windows 11 Home の、呼んだ幅のプロセスに当たる種類だけ TRUE (OS_WOW6432 は 32 ビットだけ。guest/x64shlmisc.c)。種類 0x0E・0x1C は初めだけ、0x23 はいつも、最後のエラーを変える。問うた種類を覚える @test(sake-shlwapi-core::identity tests::one_time_errors_happen_once) @test(sake::guests shlmisc::the_default_host_matches_windows) @test(sake::guests japan::shlmisc::the_japanese_host_matches_windows)
pub fn is_os(Caller { asked, word }: Caller<'_>, (kind,): (ValueType,)) -> Result<Answer, Halt> {
    let (holds, error) = os_answer(kind.0, *asked, word);
    asked.switching |= kind.0 == 0x0E;
    asked.domain |= kind.0 == 0x1C;
    let value = u32::from(holds);
    Ok(match error {
        Some(error) => Answer::fail(error, value),
        None => Answer::new(value),
    })
}

/// shlwapi.dll の版 (808 の Windows 11)。
const VERSION: DllVersion = DllVersion { file: [10, 0, 0x295A, 0x2754], platform: 1 };

/// `DllGetVersion(構造体)`。
///
/// # 契約
/// - 拒む: [`dllversion::dll_get_version`] の拒むもの
/// - 後: 版 [`VERSION`] の [`dllversion::dll_get_version`] @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn dll_get_version(mut guest: Guest<'_>, (info,): (Va,)) -> Result<Answer, Halt> {
    dllversion::dll_get_version(&mut guest, info, VERSION)
}
