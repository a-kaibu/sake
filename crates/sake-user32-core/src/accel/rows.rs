//! 資源とゲストの ACCEL の行の読み書き。

use sake_kernel32_core::codepage::cp932::{self, Encoded, Invalid};
use sake_kernel32_core::codepage::{CodePage, western_fit, western_unit};

use super::{FVIRTKEY, Row};
use crate::cases::User32Case;

/// 資源の一行の大きさ (fVirt・key・cmd・詰め物の 16 ビット 4 つ)。
const RESOURCE_ROW: usize = 8;
/// ゲストの ACCEL の一行の大きさ (fVirt のバイトと詰め物、key、cmd)。
pub const ACCEL_ROW: usize = 6;
/// 表の終わりの印 (資源の最後の行の fVirt)。
const LAST: u16 = 0x80;
/// 作るときに残る fVirt の印。
const KEPT_FLAGS: u8 = 0x7F;
/// 一つの表の最も多い行の数。
pub(super) const MAX_ROWS: u32 = 0x7FFF;

/// 表の文字の行のキーの読み書きの違い (A と W)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyText {
    /// UTF-16 のまま。
    Wide,
    /// この ANSI コードページ。
    Ansi(CodePage),
}

/// 資源の内容を行にする。
///
/// # 契約
/// - 拒む: 8 バイトの倍数でない、空、終わりの印の無い、終わりの印が最後の行だけでない内容、0x80 の他の上位のバイトの立つ fVirt は `End`
/// - 後: 各行の fVirt の下位のバイト (終わりの印を除く)・key・cmd @test(sake::guests accel::the_default_host_matches_windows)
pub fn parse(bytes: &[u8]) -> Result<Vec<Row>, User32Case> {
    let (chunks, rest) = bytes.as_chunks::<RESOURCE_ROW>();
    if !rest.is_empty() || chunks.is_empty() {
        return Err(User32Case::BrokenAcceleratorResource);
    }
    let mut rows = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let [f0, f1, k0, k1, c0, c1, _, _] = *chunk;
        let flags = u16::from_le_bytes([f0, f1]);
        let last = index.saturating_add(1) == chunks.len();
        if (flags & LAST != 0) != last || flags & !(LAST | 0x7F) != 0 {
            return Err(User32Case::BrokenAcceleratorResource);
        }
        let [low, _] = (flags & !LAST).to_le_bytes();
        rows.push(Row { flags: low, key: u16::from_le_bytes([k0, k1]), cmd: u16::from_le_bytes([c0, c1]) });
    }
    Ok(rows)
}

/// CreateAcceleratorTableA が覚える、ANSI の一バイト `byte` の文字の行のキー。
///
/// # 契約
/// - 後: 一バイトの文字列として UTF-16 にした単位 (932 の先頭のバイトは文字にならず 0) @kani(user_accel_ansi_unit) @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
#[must_use]
pub fn ansi_unit(pages: CodePage, byte: u8) -> u16 {
    match pages {
        CodePage::Western => western_unit(byte),
        CodePage::Japanese if cp932::is_lead(byte) => 0,
        CodePage::Japanese => match cp932::decode_one(byte, &[], Invalid::Replace) {
            Ok((unit, _)) => unit,
            Err(cp932::Untranslatable) => 0,
        },
    }
}

/// CopyAcceleratorTableA が書く、上位のバイトが `high` の UTF-16 の単位を ANSI にした `encoded` の、文字の行のキー。
///
/// # 契約
/// - 後: 一バイトの文字なら下位のバイトだけを替え (上位のバイトは UTF-16 のまま)、932 の二バイトの文字なら先頭のバイトを下位に置く。似た文字も無ければ `?` の一バイト @kani(user_accel_ansi_key) @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
#[must_use]
pub const fn ansi_key(encoded: Encoded, high: u8) -> u16 {
    u16::from_le_bytes(match encoded {
        Encoded::One(byte) => [byte, high],
        Encoded::Two(lead, trail) => [lead, trail],
        Encoded::Default => [b'?', high],
    })
}

/// CreateAcceleratorTableA・W が覚える文字の行のキー。
///
/// # 契約
/// - 後: UTF-16 はそのまま。ANSI は下位のバイトだけの [`ansi_unit`] @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
fn stored_key(text: KeyText, key: u16) -> u16 {
    let [low, _] = key.to_le_bytes();
    match text {
        KeyText::Wide => key,
        KeyText::Ansi(pages) => ansi_unit(pages, low),
    }
}

/// CopyAcceleratorTableA・W が書く文字の行のキー。
///
/// # 契約
/// - 後: UTF-16 はそのまま。ANSI は最も近い文字の [`ansi_key`] @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
fn copied_key(text: KeyText, key: u16) -> u16 {
    let [_, high] = key.to_le_bytes();
    match text {
        KeyText::Wide => key,
        KeyText::Ansi(CodePage::Western) => ansi_key(Encoded::One(western_fit(key)), high),
        KeyText::Ansi(CodePage::Japanese) => ansi_key(cp932::encode(key, true), high),
    }
}

/// ゲストの ACCEL の一行から、覚える行。
///
/// # 契約
/// - 後: fVirt は終わりの印を除き、詰め物は捨てる。仮想キーの行のキーはそのまま、文字の行のキーは [`stored_key`] @kani(user_accel_row_round_trip) @test(sake::guests accelmake::the_default_host_matches_windows)
#[must_use]
pub(super) fn read_row(text: KeyText, [flags, _, k0, k1, c0, c1]: [u8; ACCEL_ROW]) -> Row {
    let key = u16::from_le_bytes([k0, k1]);
    let key = if flags & FVIRTKEY == 0 { stored_key(text, key) } else { key };
    Row { flags: flags & KEPT_FLAGS, key, cmd: u16::from_le_bytes([c0, c1]) }
}

/// 覚えた行の、ゲストの ACCEL の一行。
///
/// # 契約
/// - 後: 詰め物は 0。仮想キーの行のキーはそのまま、文字の行のキーは [`copied_key`] @kani(user_accel_row_round_trip) @test(sake::guests accelmake::the_default_host_matches_windows)
#[must_use]
pub fn written_row(text: KeyText, row: Row) -> [u8; ACCEL_ROW] {
    let key = if row.flags & FVIRTKEY == 0 { copied_key(text, row.key) } else { row.key };
    let ([k0, k1], [c0, c1]) = (key.to_le_bytes(), row.cmd.to_le_bytes());
    [row.flags, 0, k0, k1, c0, c1]
}

/// 作る表の行の数。
///
/// # 契約
/// - 拒む: 0・負・32768 からは `None` (ERROR_INVALID_PARAMETER) @kani(user_accel_counts)
/// - 後: 1 から 32767 ならその数 @kani(user_accel_counts) @test(sake::guests accelmake::the_default_host_matches_windows)
#[must_use]
pub fn row_count(count: u32) -> Option<usize> {
    if count == 0 || count > MAX_ROWS { None } else { usize::try_from(count).ok() }
}
