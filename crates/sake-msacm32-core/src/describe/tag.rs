//! 形式の種類の説明 (ACMFORMATTAGDETAILSA/W) の行とバイト。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::CodePage;
use sake_mem::guest::le_bytes;
use sake_num::host_len;

use super::{Fields, narrowed, text};
use crate::answers::{INVALFLAG, NOTSUPPORTED};
use crate::builtin::{AcmDriver, every, searched};
use crate::format::TAG_PCM;
use crate::host::Layout;

#[cfg(kani)]
mod proofs;

/// szFormatTag の文字の数。
pub const ROOM: u32 = 48;
/// 全ての駆動部から、扱う駆動部の無い形式の最も大きいものを聞いた答えの、dwFormatTagIndex・dwFormatTag・cbFormatSize・fdwSupport・
/// cStandardFormats。名前は PCM。
const NONE_LARGEST: [u32; 5] = [0, 1, 16, 0, 16];

/// 聞き方 (fdwDetails)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    /// ACM_FORMATTAGDETAILSF_INDEX: 駆動部の中の番号。
    Index,
    /// ACM_FORMATTAGDETAILSF_FORMATTAG: 形式の番号。
    Tag,
    /// ACM_FORMATTAGDETAILSF_LARGESTSIZE: 最も大きい形式。
    Largest,
}

/// 聞いた番号と形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// dwFormatTagIndex。
    pub index: u32,
    /// dwFormatTag。
    pub tag: u32,
}

/// 旗 `flags` の聞き方。
///
/// # 契約
/// - 拒む: ACM_FORMATTAGDETAILSF_QUERYMASK の外は MMSYSERR_INVALFLAG、中の知らない値は MMSYSERR_NOTSUPPORTED
/// - 後: 0・1・2 の聞き方 @kani(acm_tag_queries) @test(sake::guests acmedge::the_default_host_matches_windows)
pub const fn query(flags: u32) -> Result<Query, u32> {
    match flags {
        0 => Ok(Query::Index),
        1 => Ok(Query::Tag),
        2 => Ok(Query::Largest),
        3..=15 => Err(NOTSUPPORTED),
        16.. => Err(INVALFLAG),
    }
}

/// 構造体のバイト数。
///
/// # 契約
/// - 後: 六つの語と、文字の欄 @kani(acm_tag_queries)
#[must_use]
pub const fn size(kind: Encoding) -> u32 {
    Layout { head: 24, letters: ROOM }.full(matches!(kind, Encoding::Wide))
}

/// 一つの答え: dwFormatTagIndex から cStandardFormats までの語と szFormatTag。
pub type Row = ([u32; 5], &'static [u8]);

/// 駆動部 `driver` の形式の種類と、その中の番号。
///
/// # 契約
/// - 後: 番号の順 @test(sake::guests dxsound::the_default_host_matches_windows)
fn rows(driver: &AcmDriver) -> Vec<Row> {
    (0u32..).zip(driver.tags).map(|(index, ([tag, size, support, count], name))| ([index, *tag, *size, *support, *count], *name)).collect()
}

/// `rows` の中の、形式 `tag` (0 ならどれでも) の最も大きいもの。同じ大きさなら初めのもの。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 他のどれも cbFormatSize が大きくない @test(sake::guests acmadmin::the_default_host_matches_windows)
fn largest(rows: Vec<Row>, tag: u32) -> Option<Row> {
    let mut best: Option<Row> = None;
    for row in rows {
        let ([_, own, size, ..], _) = row;
        if (tag == 0 || own == tag) && best.is_none_or(|([_, _, most, ..], _)| size > most) {
            best = Some(row);
        }
    }
    best
}

/// [`NONE_LARGEST`] の名前。
///
/// # 契約
/// - 拒む: PCM を扱う駆動部が無ければ `None`
/// - 後: PCM の変換の付けた PCM の名前 @test(sake::guests acmadmin::the_default_host_matches_windows)
fn nothing() -> Option<&'static [u8]> {
    searched().into_iter().flat_map(|(_, driver)| driver.tags).find(|([tag, ..], _)| *tag == u32::from(TAG_PCM)).map(|(_, name)| *name)
}

/// `row` の語と名前を、文字の種類 `kind` の dwFormatTagIndex から後のバイトにする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない名前なら `None`
/// - 後: 語と、後ろを 0 で埋めた名前 @test(prop_the_tags_are_found_in_their_drivers) @test(sake::guests acmadmin::the_default_host_matches_windows)
#[must_use]
pub fn bytes(code_page: CodePage, (words, name): Row, kind: Encoding) -> Option<Vec<u8>> {
    let mut bytes = le_bytes(&words);
    bytes.extend(text(code_page, name, kind, host_len(ROOM))?);
    Some(bytes)
}

/// 開いた駆動部 `driver` の、聞き方 `query` の行。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 番号か形式の一致する行、最も大きいものは [`largest`] @test(prop_the_tags_are_found_in_their_drivers) @test(sake::guests acmadmin::the_default_host_matches_windows)
#[must_use]
pub fn of(driver: &AcmDriver, query: Query, Asked { index, tag }: Asked) -> Option<Row> {
    let own = rows(driver);
    match query {
        Query::Index => own.into_iter().find(|([at, ..], _)| *at == index),
        Query::Tag => own.into_iter().find(|([_, known, ..], _)| *known == tag),
        Query::Largest => largest(own, tag),
    }
}

/// 全ての駆動部から探す、聞き方 `query` の行。
///
/// # 契約
/// - 拒む: 扱う駆動部の無い形式は `None`。最も大きいものだけは [`NONE_LARGEST`]
/// - 後: 形式は PCM の変換を初めに探し、最も大きいものは全ての駆動部から選ぶ @test(prop_the_tags_are_found_in_their_drivers) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
#[must_use]
pub fn anywhere(query: Query, tag: u32) -> Option<Row> {
    match query {
        Query::Index | Query::Tag => searched().into_iter().flat_map(|(_, driver)| rows(driver)).find(|([_, known, ..], _)| *known == tag),
        Query::Largest => largest(every().into_iter().flat_map(|(_, driver)| rows(driver)).collect(), tag).or_else(|| nothing().map(|name| (NONE_LARGEST, name))),
    }
}

/// 駆動部の答えた ACMFORMATTAGDETAILSW `block` の、dwFormatTagIndex から後を文字の種類 `kind` にする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない名前なら `None`
/// - 後: 語はそのまま。名前は初めの 0 までを直し、後ろは 0 @test(prop_the_tags_are_found_in_their_drivers) @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn converted(code_page: CodePage, block: Vec<u8>, kind: Encoding) -> Option<Vec<u8>> {
    let mut bytes = match kind {
        Encoding::Wide => block,
        Encoding::Ansi => narrowed(code_page, &block, Fields { words: 24, rooms: &[ROOM] })?,
    };
    // cbStruct は呼び手の書いたまま。
    bytes.drain(..4.min(bytes.len()));
    Some(bytes)
}
