//! 完全な名前を書く関数 (kernel32 の `GetFullPathNameA`・`GetFullPathNameW`)。
//!
//! 名前を開かずに、文字だけで畳む (guest/fullname.golden・guest/fullpathw.golden)。
//! - 頭は、`\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\` (現在のドライブ)、`X:` (現在のドライブなら現在のディレクトリ、他は大文字にした
//!   ドライブの根)、他は現在のディレクトリ。`..` は頭より上へ行かない。
//! - 区切りは `\` と `/` で、`\` にして続きを一つにする。
//! - 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる名前)、途中の部分は前が点でない終わりの点を一つだけ落とす。
//! - DOS のデバイスの名前 (終わりの点・空白・コロンを除いて比べる) は `\\.\` を付けただけの名前になる。道筋の中では `NUL` だけがデバイス。
//! - 使えない字 (`*`・`?`) も無いドライブもそのまま。成功は最後のエラーを変えず、空の名前は ERROR_INVALID_NAME で 0。
//!
//! A 版は、名前を UTF-16 にして同じに畳み、既定の ANSI コードページのバイトへ戻す。

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Slot;
use sake_kernel32_core::files::fullpath::{Full, MOST_UNITS, fold};
use sake_kernel32_core::files::names::NamePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Directories, broken, refused};
use crate::path::{MAX_PATH_CHARS, PathError, answer_units, current_units, decode, terminated};

/// UTF-16 の名前 `name` の、現在のディレクトリ `current` での完全な名前 ([`fold`])。
///
/// # 契約
/// - 拒む: [`fold`] の拒む名前は `None`
/// - 後: [`fold`] の答え @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests fullpathw::the_default_host_matches_windows)
#[must_use]
pub fn full_units(name: &[u16], current: &HostPath) -> Option<Full<u16>> {
    fold(name, &current_units(current))
}

/// ANSI の名前 `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: `decode`・[`answer_units`] の拒む名前。[`fold`] の拒む名前は `None`
/// - 後: UTF-16 にした名前の [`fold`] のバイトと、最後の部分の始まりのバイトの位置。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(sake::guests japan::sjispath::the_japanese_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn full_name(name: &[u8], page: NamePage, current: &HostPath) -> Result<Option<Full<u8>>, PathError> {
    let Some(Full { bytes: units, part, joined }) = full_units(&decode(name, page)?, current) else { return Ok(None) };
    let part = match part {
        Some(at) => Some(answer_units(units.get(..at).absent_default(Absent::PastEnd), page.answers())?.len()),
        None => None,
    };
    Ok(Some(Full { bytes: answer_units(&units, page.answers())?, part, joined }))
}

/// 最後の部分の位置 `part` (単位の大きさ `width` の数) の、入れ物 `buffer` の中の番地。
fn part_address(buffer: u32, part: Option<usize>, width: u32) -> Result<u32, Halt> {
    let Some(part) = part else { return Ok(0) };
    u32::try_from(part).ok().and_then(|index| (Slot { table: buffer, index, width }).address()).ok_or_else(|| broken("名前の部分の番地"))
}

/// ERROR_INVALID_NAME などの最後のエラーで 0 を返す答え。
const fn failed(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// `GetFullPathNameA(name, size, buffer, file_part)`。
///
/// # 契約
/// - 拒む: 名前が収まる大きさの NULL の入れ物と、既定の ANSI コードページで読めない名前
/// - 後: 入れ物に収まれば完全な名前と終わりの 0 を書き、名前の部分の位置を `file_part` に書いて (区切りで終われば NULL)、名前の長さを返す。収まらなければ何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない。NULL と空と空白だけの名前は 0 と ERROR_INVALID_NAME、32766 バイトを超える名前は 0 と ERROR_INVALID_PARAMETER、畳む前の長さが 259 を超える名前は 0 と ERROR_FILENAME_EXCED_RANGE (32766 を超えれば ERROR_INVALID_NAME) @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests japan::sjispath::the_japanese_host_matches_windows)
///
/// # Errors
/// 上の拒むものと触れられないメモリ。
pub fn get_full_path_name_a(state: &mut dyn Directories, (name, size, buffer, file_part): (Va, DataLength, Va, WordOut)) -> Result<Answer, Halt> {
    if name.get() == 0 {
        return Ok(failed(WinError::INVALID_NAME));
    }
    let Some(text) = state.guest().c_string(name, MOST_UNITS.saturating_add(1))? else {
        return Ok(failed(WinError::INVALID_PARAMETER));
    };
    let Some(full) = full_name(&text, state.name_page(), state.current_dir()).map_err(refused)? else {
        return Ok(failed(WinError::INVALID_NAME));
    };
    if full.joined > MAX_PATH_CHARS {
        return Ok(failed(WinError::FILENAME_EXCED_RANGE));
    }
    let length = u32::try_from(full.bytes.len()).map_err(|_| broken("完全な名前の長さ"))?;
    if length >= size.0 {
        return Ok(Answer::new(length.saturating_add(1)));
    }
    if buffer.get() == 0 {
        return Err(Halt::Refused(Kernel32Case::NullBuffer.into()));
    }
    let mut guest = state.guest();
    guest.write(buffer, &[full.bytes.as_slice(), &[0]].concat())?;
    if file_part.at().get() != 0 {
        guest.write(file_part.at(), &file_part.encoded(part_address(buffer.get(), full.part, 1)?))?;
    }
    Ok(Answer::new(length))
}

/// `GetFullPathNameW(name, size, buffer, file_part)`。
///
/// # 契約
/// - 拒む: 32766 単位を超える名前
/// - 後: NULL と [`fold`] の拒む名前は 0 と ERROR_INVALID_NAME (何も書かない)。入れ物に収まれば完全な名前と終わりの 0 を書いて名前の長さを返す。収まらなければ (大きさが 0 でなければ終わりの 0 だけを書いて) 終わりの 0 を含めた長さを返す。`file_part` には最後の部分の番地 (無いか収まらなければ NULL)。最後のエラーは変えない @test(sake::guests fullpathw::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと触れられないメモリ。
pub fn get_full_path_name_w(state: &mut dyn Directories, (name, size, buffer, file_part): (Va, DataLength, Va, WordOut)) -> Result<Answer, Halt> {
    if name.get() == 0 {
        return Ok(failed(WinError::INVALID_NAME));
    }
    let Some(text) = state.guest().wide_string(name, MOST_UNITS.saturating_add(1))? else {
        return Err(Halt::Refused(Kernel32Case::NameOverMaxPath.into()));
    };
    let Some(full) = full_units(&text, state.current_dir()) else {
        return Ok(failed(WinError::INVALID_NAME));
    };
    let length = u32::try_from(full.bytes.len()).map_err(|_| broken("完全な名前の長さ"))?;
    let fits = length < size.0;
    let mut guest = state.guest();
    if size.0 != 0 {
        let shown = if fits { full.bytes.as_slice() } else { &[] };
        guest.write(buffer, &terminated(shown))?;
    }
    if file_part.at().get() != 0 {
        let part = if fits { part_address(buffer.get(), full.part, 2)? } else { 0 };
        guest.write(file_part.at(), &file_part.encoded(part))?;
    }
    Ok(Answer::new(if fits { length } else { length.saturating_add(1) }))
}
