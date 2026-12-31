//! `GetVersionExA`・`GetVersionExW`・`GetVersion`。
//!
//! 互換の宣言 (manifest の supportedOS) の無い実行ファイルに Windows 8 以後の Windows が見せる版
//! 6.2.9200 (Windows 8) を返す (sake は実行ファイルの manifest を読まない。guest/version.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Kernel32Case;
use crate::counts::Packed;
use crate::memory::regions::At as Offset;
use crate::word::TRUE;

/// OSVERSIONINFO の文字の幅ごとの大きさ。
#[derive(Clone, Copy)]
struct Form {
    /// OSVERSIONINFOA・OSVERSIONINFOW の大きさ。szCSDVersion の終わりで、EX の構造の後ろの欄の場所。
    plain: u32,
    /// OSVERSIONINFOEXA・OSVERSIONINFOEXW の大きさ。
    ex: u32,
    /// 空の szCSDVersion (終わりの 0 の一文字)。
    empty: &'static [u8],
}

/// szCSDVersion の後ろの欄。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tail {
    /// OSVERSIONINFO には無い。
    Absent,
    /// OSVERSIONINFOEX の先頭からの場所。
    At(u32),
}

impl Form {
    /// 大きさ `size` の構造の、szCSDVersion の後ろの欄の場所。
    ///
    /// # 契約
    /// - 拒む: 二つのどちらの大きさでもなければ `None` (GetVersionEx は ERROR_INSUFFICIENT_BUFFER)
    /// - 後: OSVERSIONINFO なら後ろの欄が無く `Tail::Absent`、OSVERSIONINFOEX なら場所 @kani(version_structure_sizes) @test(sake::guests wideenv::the_default_host_matches_windows)
    const fn tail(self, size: u32) -> Option<Tail> {
        if size == self.plain {
            Some(Tail::Absent)
        } else if size == self.ex {
            Some(Tail::At(self.plain))
        } else {
            None
        }
    }
}

/// ANSI の構造。
const NARROW: Form = Form { plain: 148, ex: 156, empty: &[0] };

/// UTF-16 の構造 (guest/wideenv.golden の version.*)。
const WIDE: Form = Form { plain: 276, ex: 284, empty: &[0, 0] };

/// 版 (major・minor・build) と VER_PLATFORM_WIN32_NT。
const VERSION: [u32; 4] = [6, 2, 9200, 2];

/// VER_SUITE_SINGLEUSERTS | VER_SUITE_PERSONAL (Windows 11 Home の 808 の値。guest/versionex.golden の suite)。
const SUITE_MASK: u16 = 0x0300;

/// VER_NT_WORKSTATION。
const PRODUCT_WORKSTATION: u8 = 1;

/// OSVERSIONINFOEXA の szCSDVersion の後ろの 8 バイト: wServicePackMajor・wServicePackMinor (ともに 0)、wSuiteMask、
/// wProductType、wReserved (0)。
///
/// # 契約
/// - 後: サービスパック 0.0、wSuiteMask 0x300、wProductType 1 (VER_NT_WORKSTATION)、wReserved 0 (guest/versionex.golden の sp・suite・product・reserved) @test(sake::guests versionex::the_default_host_matches_windows) @kani(version_ex_tail)
const fn ex_tail() -> [u8; 8] {
    let [suite_low, suite_high] = SUITE_MASK.to_le_bytes();
    [0, 0, 0, 0, suite_low, suite_high, PRODUCT_WORKSTATION, 0]
}

/// 構造 `info` へ OS の版を書く (GetVersionExA・GetVersionExW)。
///
/// 大きさが `form` の二つの一方なら版 6.2.9200 と VER_PLATFORM_WIN32_NT と空の szCSDVersion (終わりの 0 の一文字だけ) を書いて TRUE で最後のエラーを変えない。EX の大きさなら加えて [`ex_tail`] を書く (構造の後ろは書かない)。他の大きさは FALSE と ERROR_INSUFFICIENT_BUFFER。
fn answer_version(mut guest: Guest<'_>, form: Form, info: Va) -> Result<Answer, Halt> {
    let size = refuse_fault(guest.words::<1>(info), Kernel32Case::UnreadablePlace)?;
    let [size] = size;
    let Some(tail) = form.tail(size) else {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    };
    let mut bytes: Vec<u8> = VERSION.iter().flat_map(|word| word.to_le_bytes()).collect();
    // Windows 実機は szCSDVersion の終わりの 0 の一文字だけを書き、残りは変えない。
    bytes.extend_from_slice(form.empty);
    refuse_fault(guest.write(info.wrapping_add(4), &bytes), Kernel32Case::UnwritablePlace)?;
    if let Tail::At(offset) = tail {
        refuse_fault(guest.write(Va::new(Offset { base: info.get(), offset }.address()), &ex_tail()), Kernel32Case::UnwritablePlace)?;
    }
    Ok(Answer::new(TRUE))
}

/// `GetVersionExA(構造)`。
///
/// # 契約
/// - 拒む: 読めないか書けない構造は扱わない
/// - 後: ANSI の構造に版を書く @test(only_the_two_sizes_are_filled) @test(sake::guests version::the_default_host_matches_windows) @test(sake::guests versionex::the_default_host_matches_windows)
///
/// # Errors
/// 読めないか書けない構造。
pub fn get_version_ex_a(guest: Guest<'_>, (info,): (Va,)) -> Result<Answer, Halt> {
    answer_version(guest, NARROW, info)
}

/// `GetVersionExW(構造)`。
///
/// # 契約
/// - 拒む: [`get_version_ex_a`] と同じ
/// - 後: UTF-16 の構造に版を書く @test(only_the_two_sizes_are_filled) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// # Errors
/// [`get_version_ex_a`] と同じ。
pub fn get_version_ex_w(guest: Guest<'_>, (info,): (Va,)) -> Result<Answer, Halt> {
    answer_version(guest, WIDE, info)
}

/// GetVersion の値: 下位の語の下位のバイトに major、上位のバイトに minor、上位の語にビルド番号
/// (VER_PLATFORM_WIN32_NT なので最上位のビットは 0)。
const fn packed_version() -> u32 {
    let [major, minor, build, _] = VERSION;
    Packed { major, minor, build }.word()
}

/// `GetVersion()`。
///
/// # 契約
/// - 後: GetVersionExA と同じ版 6.2.9200 を詰めた 0x23F00206 を返し、最後のエラーを変えない @test(sake::guests version::the_default_host_matches_windows)
///
/// # Errors
/// 無し。
pub const fn get_version(_: Guest<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(packed_version()))
}
