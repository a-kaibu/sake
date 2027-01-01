//! SHGFI_EXETYPE の答え (guest/shexe.golden)。名前の拡張子で中身を読むかが決まり、読むのは `.exe` だけである。

use sake_winapi::error::WinError;

use super::names;

#[cfg(test)]
mod tests;

/// 実行形式の種類を何から決めるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// `.bat` と `.cmd`: 中身を読まず、コンソールの PE ([`PE`])。
    Batch,
    /// `.com`: 中身を読まず、MS-DOS ([`MZ`])。
    Command,
    /// `.exe`: ファイルの中身から決める ([`of_contents`])。
    Program,
    /// 他の名前: 0。
    Other,
}

/// コンソールの PE の答え (`PE` の 2 バイト)。
pub const PE: u32 = 0x4550;
/// MS-DOS の実行形式の答え (`MZ` の 2 バイト)。
pub const MZ: u32 = 0x5A4D;
/// 16 ビット Windows の実行形式の答えの下の語 (`NE` の 2 バイト)。
const NE: u32 = 0x454E;
/// IMAGE_DOS_HEADER の大きさ。
const DOS_HEADER: usize = 64;
/// IMAGE_NT_HEADERS32 の大きさ。64 ビットの実行ファイルもこの大きさだけ読む。
const NT_HEADERS: usize = 0xF8;
/// IMAGE_OS2_HEADER の大きさ。
const NE_HEADER: usize = 64;
/// IMAGE_SUBSYSTEM_WINDOWS_GUI。
const GUI: u16 = 2;

/// 名前 `name` の拡張子の組。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに、最後の部分の拡張子から @test(prop_the_family_follows_the_extension)
#[must_use]
pub fn family(name: &[u8]) -> Family {
    let Some((_, Some(extension))) = names::split(name) else {
        return Family::Other;
    };
    if extension.eq_ignore_ascii_case(b"exe") {
        Family::Program
    } else if extension.eq_ignore_ascii_case(b"com") {
        Family::Command
    } else if extension.eq_ignore_ascii_case(b"bat") || extension.eq_ignore_ascii_case(b"cmd") {
        Family::Batch
    } else {
        Family::Other
    }
}

/// `bytes` の `at` からの 16 ビットの値。
fn half(bytes: &[u8], at: usize) -> Option<u16> {
    let (low, high) = (bytes.get(at)?, bytes.get(at.checked_add(1)?)?);
    Some(u16::from_le_bytes([*low, *high]))
}

/// PE のヘッダー `headers` の答え: GUI は `PE` とサブシステムの版、他は `PE`。
fn portable(headers: &[u8]) -> Option<u32> {
    if half(headers, 0x5C)? != GUI {
        return Some(PE);
    }
    let (major, minor) = (half(headers, 0x48)?, half(headers, 0x4A)?);
    Some(PE | (u32::from(major & 0xFF) << 24) | (u32::from(minor & 0xFF) << 16))
}

/// NE のヘッダー `header` の答え: 対象が Windows か不明なら `NE` と求める版、他は MS-DOS。
fn segmented(header: &[u8]) -> Option<u32> {
    let target = *header.get(0x36)?;
    if target != 0 && target != 2 {
        return Some(MZ);
    }
    Some(NE | (u32::from(half(header, 0x3E)?) << 16))
}

/// 空でない `.exe` の中身 `file` の答えと最後のエラー。ヘッダーを読み切れない所は ERROR_ACCESS_DENIED。
///
/// # 契約
/// - 後: MZ でなければ 0、読み切れる PE と NE はそのヘッダーの答え、他は MS-DOS @test(prop_any_contents_give_a_measured_answer) @test(sake::guests shexe::the_default_host_matches_windows)
#[must_use]
pub fn of_contents(file: &[u8]) -> (u32, WinError) {
    let Some(dos) = file.get(..DOS_HEADER) else {
        return (0, WinError::ACCESS_DENIED);
    };
    if !dos.starts_with(b"MZ") {
        return (0, WinError::SUCCESS);
    }
    let (Some(low), Some(high)) = (half(dos, 0x3C), half(dos, 0x3E)) else {
        return (0, WinError::ACCESS_DENIED);
    };
    // 負の位置は読みに行けない。
    if high >= 0x8000 {
        return (MZ, WinError::SUCCESS);
    }
    let offset = u32::from(low) | (u32::from(high) << 16);
    let cut = (MZ, WinError::ACCESS_DENIED);
    let Some(rest) = file.get(sake_num::host_len(offset)..) else {
        return cut;
    };
    let Some(signature) = rest.get(..4) else {
        return cut;
    };
    let answer = if signature == b"PE\0\0" {
        rest.get(..NT_HEADERS).and_then(portable)
    } else if signature.starts_with(b"NE") {
        rest.get(..NE_HEADER).and_then(segmented)
    } else {
        Some(MZ)
    };
    match answer {
        Some(value) => (value, WinError::SUCCESS),
        None => cut,
    }
}
