//! A と W の関数の、文字列の読み書きの違い。

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{ansi, best_fit, western_unit};
use crate::win::user32::User;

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
    /// 既定の ANSI コードページの A の関数の単位。
    ///
    /// # 契約
    /// - 後: スレッドの既定のコードページの `Ansi` @test(sake::guests menuwide::the_default_host_matches_windows)
    pub const fn narrow(ctx: &Ctx<'_, '_, User>) -> Text {
        Text::Ansi(ctx.core().code_page)
    }

    /// ゲストの 0 で終わる文字列を UTF-16 にする。
    ///
    /// # 契約
    /// - 拒む: 読めない・長すぎる文字列、932 で CP932 として正しくない文字列、kome の失敗なら `End`
    /// - 後: W はそのままの単位、A はコードページで変換した単位 (1252 はバイトごとの表の文字、932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ) @test(sake::guests menuwide::the_default_host_matches_windows) @test(sake::guests insertmenu::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読む途中で止まる @test(sake::guests menuwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
    #[flux_rs::spec(fn(Self, &mut Ctx<User>, &str, u32) -> Result<Vec<u16>, End>)]
    pub fn read(self, ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<Vec<u16>, End> {
        let refused = unsupported(api, User32Case::UnreadableOrLongName);
        let process = ctx.core().process;
        match self {
            Text::Wide => {
                let Ok(Some(text)) = abi::read_wide(process, ctx.env(), Va::new(at), TEXT_LIMIT).or_fault()? else { return Err(refused) };
                Ok(text.units().to_vec())
            }
            Text::Ansi(pages) => {
                let Ok(Some(bytes)) = abi::read_c_string(process, ctx.env(), Va::new(at), TEXT_LIMIT).or_fault()? else { return Err(refused) };
                match pages {
                    CodePage::Western => Ok(bytes.iter().map(|&byte| western_unit(byte)).collect()),
                    CodePage::Japanese => cp932::decode(&bytes, Invalid::Fail).map_err(|_| unsupported(api, User32Case::NameInvalidCp932In932)),
                }
            }
        }
    }

    /// UTF-16 の文字列を、この単位の並びのバイトにする。
    ///
    /// # 契約
    /// - 後: W は単位の little endian。A の 1252 は最も近い文字のバイト (無ければ `?`)、932 は WideCharToMultiByte(932, 0) と同じバイト @test(sake::guests menuwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(Self, &[u16]) -> Vec<u8>)]
    fn encoded(self, units: &[u16]) -> Vec<u8> {
        match self {
            Text::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
            Text::Ansi(CodePage::Western) => units.iter().map(|&unit| best_fit::western(unit).unwrap_or(b'?')).collect(),
            Text::Ansi(CodePage::Japanese) => ansi(units, CodePage::Japanese).unwrap_or_default(),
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
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, &[u16], Option<usize>) -> Copied)]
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
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(usize, Option<usize>) -> Option<usize>)]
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
/// - 後: `room` か、`room` が 2 バイトの文字の途中なら一つ少ない数 @kani(user_text_whole_characters) @test(sake::guests menusplit_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (在るバイトだけを見る)
#[flux_rs::spec(fn(&[u8], usize) -> usize)]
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
