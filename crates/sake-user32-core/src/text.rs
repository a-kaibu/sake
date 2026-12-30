//! A と W の関数の、文字列の読み書きの違い。

use sake_core::end::Case;
use sake_kernel32_core::codepage::cp932::{self, Invalid};
use sake_kernel32_core::codepage::{CodePage, cp932_bytes, western_fit, western_unit};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use crate::cases::User32Case;

/// 文字列を読む最も長い単位の数。
const TEXT_LIMIT: usize = 4096;

/// 文字列の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// UTF-16 のまま。
    Wide,
    /// この ANSI コードページ。
    Ansi(CodePage),
}

impl Text {
    /// 番地 `at` の 0 で終わる文字列を UTF-16 で読む。
    ///
    /// # Errors
    ///
    /// 読めないか長すぎる文字列、932 で正しくない CP932 は扱わない。
    ///
    /// # 契約
    /// - 後: ワイドはそのまま、ANSI はコードページで広げる @test(names_read_in_the_code_page) @test(sake::guests menuwide::the_default_host_matches_windows)
    pub fn read(self, guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
        let refused = || Halt::Refused(Case::from(User32Case::UnreadableOrLongName));
        match self {
            Text::Wide => refuse_fault(guest.wide_string(at, TEXT_LIMIT), User32Case::UnreadableOrLongName)?.ok_or_else(refused),
            Text::Ansi(pages) => {
                let bytes = refuse_fault(guest.c_string(at, TEXT_LIMIT), User32Case::UnreadableOrLongName)?.ok_or_else(refused)?;
                match pages {
                    CodePage::Western => Ok(bytes.iter().map(|&byte| western_unit(byte)).collect()),
                    CodePage::Japanese => cp932::decode(&bytes, Invalid::Fail).map_err(|_| Halt::Refused(Case::from(User32Case::NameInvalidCp932In932))),
                }
            }
        }
    }

    /// UTF-16 の文字列を、この単位の並びのバイトにする。
    ///
    /// # 契約
    /// - 後: W は単位の little endian。A の 1252 は最も近い文字のバイト (無ければ `?`)、932 は WideCharToMultiByte(932, 0) と同じバイト @test(sake::guests menuwide::the_default_host_matches_windows)
    fn encoded(self, units: &[u16]) -> Vec<u8> {
        match self {
            Text::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
            Text::Ansi(CodePage::Western) => units.iter().map(|&unit| western_fit(unit)).collect(),
            Text::Ansi(CodePage::Japanese) => cp932_bytes(units),
        }
    }

    /// 単位の一つのバイトの数。
    ///
    /// # 契約
    /// - 後: W は 2、A は 1 @kani(user_text_copies)
    #[flux_rs::spec(fn(Self) -> usize{v: v == 1 || v == 2})]
    const fn width(self) -> usize {
        match self {
            Text::Wide => 2,
            Text::Ansi(_) => 1,
        }
    }

    /// 文字列 `units` の長さ (単位の数) と、`capacity` 個の入れ物 (`None` なら限りなし) へ書くもの。
    ///
    /// # 契約
    /// - 後: `length` は文字列の単位の数。`written` は [`fitting`] の数 (932 で 2 バイトの文字の途中になるなら [`whole`] の数) で、`bytes` はその単位と終わりの 0。入れ物が 0 個なら何も書かない @test(sake::guests menuwide::the_default_host_matches_windows) @test(sake::guests menuquery::the_default_host_matches_windows)
    #[must_use]
    pub fn copy(self, units: &[u16], capacity: Option<usize>) -> Copied {
        let mut bytes = self.encoded(units);
        let width = self.width();
        let length = match self {
            Text::Wide => units.len(),
            Text::Ansi(_) => bytes.len(),
        };
        let Some(room) = fitting(length, capacity) else { return Copied { length, written: 0, bytes: Vec::new() } };
        let written = match self {
            Text::Ansi(CodePage::Japanese) if room < length => whole(&bytes, room),
            Text::Wide | Text::Ansi(_) => room,
        };
        bytes.truncate(written.saturating_mul(width));
        bytes.resize(bytes.len().saturating_add(width), 0);
        Copied { length, written, bytes }
    }
}

/// 長さ `length` の文字列のうち、終わりの 0 と一緒に `capacity` 個の入れ物 (`None` なら限りなし) に入る単位の数。
///
/// # 契約
/// - 拒む: 0 個の入れ物は `None` (終わりの 0 も書かない)
/// - 後: 他は長さと、入れ物より一つ少ない数の小さい方 @kani(user_text_copies) @test(sake::guests menuwide::the_default_host_matches_windows)
const fn fitting(length: usize, capacity: Option<usize>) -> Option<usize> {
    match capacity {
        None => Some(length),
        Some(0) => None,
        Some(room) => Some(if length < room { length } else { room.saturating_sub(1) }),
    }
}

/// CP932 の文字列 `bytes` の初めの `room` バイトに、丸ごと入る文字のバイトの数。
///
/// # 契約
/// - 後: `room` か、`room` が 2 バイトの文字の途中なら一つ少ない数 @kani(user_text_whole_characters) @test(sake::guests japan::menusplit::the_japanese_host_matches_windows)
fn whole(bytes: &[u8], room: usize) -> usize {
    let mut at = 0_usize;
    while at < room {
        let step = if bytes.get(at).is_some_and(|&byte| cp932::is_lead(byte)) { 2 } else { 1 };
        let Some(next) = at.checked_add(step).filter(|&next| next <= room) else { break };
        at = next;
    }
    at
}

/// 入れ物へ書く文字列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    /// 文字列の全体の長さ (単位の数)。
    pub length: usize,
    /// 書く単位の数 (終わりの 0 を除く)。
    pub written: usize,
    /// 書くバイト (終わりの 0 を含む。入れ物が無ければ空)。
    pub bytes: Vec<u8>,
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
