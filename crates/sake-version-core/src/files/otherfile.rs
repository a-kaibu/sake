//! 実行ファイル自身でないファイルの版の情報: 全体の中身から PE の資源を読む。Windows 実機 (guest/verother.golden) で測った。

use sake_kernel32_core::resources::Screen;
use sake_num::host_len;
use sake_pe::{Image, Width};
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::choosing::{Chosen, choose};
use super::{Found, NO_VERSION, checked, refused};
use crate::VersionCase;

/// 空のファイルのエラー (empty.*)。
pub(super) const EMPTY: WinError = WinError::RESOURCE_DATA_NOT_FOUND;
/// PE でないファイルのエラー (text.*・mz.*)。
const NOT_IMAGE: WinError = WinError::RESOURCE_DATA_NOT_FOUND;

/// ファイルの中身 `file` の、画面の言語 `screen` で選ぶ版の情報の資源。PE の印の無いファイルと版の情報の無い PE はそのエラー。
pub(super) fn info_of(file: &[u8], screen: Screen) -> Result<Found, Halt> {
    if !signed(file) {
        return Ok(Err(NOT_IMAGE));
    }
    // PE32 と PE32+、DLL の印のあるファイルと無いファイルは別の入口で読む。
    if let Ok(image) = sake_pe::parse::<u32>(file).or_else(|_| sake_pe::parse_dll(file)) {
        return of_image(&image, screen);
    }
    let Ok(image) = sake_pe::parse::<u64>(file).or_else(|_| sake_pe::parse_dll(file)) else { return Err(refused(VersionCase::NotExecutable)) };
    of_image(&image, screen)
}

/// 読んだイメージ `image` の、画面の言語 `screen` で選ぶ版の情報の資源。
fn of_image<A: Width>(image: &Image<A>, screen: Screen) -> Result<Found, Halt> {
    let data = match choose(image.resources.as_ref(), screen) {
        Chosen::At(data) => data,
        Chosen::Absent => return Ok(Err(NO_VERSION)),
        Chosen::Unmeasured => return Err(refused(VersionCase::UnmeasuredLanguage)),
    };
    let rest = image.contents.get(host_len(data.rva)..);
    let bytes = rest.and_then(|rest| rest.get(..host_len(data.size))).ok_or(refused(VersionCase::UnreadableVersionInfo))?;
    checked(bytes.to_vec()).map(Ok)
}

/// PE の印 (先頭の "MZ" と、位置 0x3C の指す "PE\0\0") があるか。
pub(super) fn signed(file: &[u8]) -> bool {
    if !file.starts_with(b"MZ") {
        return false;
    }
    let Some(at) = file.get(0x3C..0x40).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()) else { return false };
    let at = host_len(u32::from_le_bytes(at));
    file.get(at..at.saturating_add(4)) == Some(b"PE\0\0")
}
