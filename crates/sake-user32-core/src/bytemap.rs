//! user32 のバイトごとの写し。
//!
//! OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA (OEM と ANSI の文字の変換) と
//! CharLowerA・CharLowerBuffA・CharLowerW・CharLowerBuffW (小文字への写し)、CharUpperA・CharUpperBuffA・CharUpperW・
//! CharUpperBuffW (大文字への写し)。大文字は小文字と同じ形で LCMAP_UPPERCASE の写し (guest/charupper.golden・charupper.ja-golden)。
//!
//! Windows 実機 (CI は OEM 437・ANSI 1252) で測った規則:
//! - OEM と ANSI (guest/oemchar.golden): バイトごとの写しで、表 (`OEM_TO_CHAR`・`CHAR_TO_OEM`) は golden から build.rs が
//!   作る (build/oem.rs)。OemToCharA・CharToOemA は元の終わりの 0 まで写し (0 も書く)、TRUE を返す。同じ場所へも写せる。
//!   元か先 (か両方) が NULL なら FALSE。元の一つ後ろへ写すと、Windows は 1 バイトずつ写しながら元の終わりの 0 を探すので、
//!   写した文字が元を伸ばし続けて access violation で止まる。sake はこの例外を作らないので、先が元の中 (元より後ろ) を
//!   指せば `Unsupported`。Buff の形はちょうど長さのバイトを写す (終わりの 0 の後ろも写す)。長さ 0 は何も書かずに TRUE。
//! - 小文字 (guest/charlower.golden): CharLowerA の一バイトの写しは、ANSI のバイトを UTF-16 の文字へ読み、LCMapStringW の
//!   LCMAP_LOWERCASE の写し (guest/casemap.golden) で小文字にし、ANSI のバイトへ戻したもの (1252 の 256 バイトの全てで
//!   実機と同じ)。上位の語が 0 の引数は一つの文字で、写した文字を返す (NULL は 0)。他は終わりの 0 まで同じ場所で写し、
//!   元のポインタを返す。CharLowerBuffA はちょうど長さのバイト (終わりの 0 の後ろも) を写して長さを返す (NULL と長さ 0
//!   は 0)。CharLowerW は LCMapStringW の LCMAP_LOWERCASE と全ての単位で同じ。
//!   CharLowerBuffW・CharUpperBuffW はちょうど長さの単位 (終わりの 0 の後ろも) を同じ写しで写して長さを返す (guest/chartype.golden)。
//! - どれも最後のエラーは変えない。
//!
//! 日本語版 Windows 実機 (OEM と ANSI がどちらも 932、guest/oemchar.ja-golden・guest/charlower.ja-golden):
//! - OEM と ANSI は同じコードページなので、どのバイトもそのまま写す (先頭のバイトも文字の無いバイトも)。
//! - CharLowerA の一つの文字は、932 の表で一つの文字に読めればその小文字 (一バイトに戻せるとき)、先頭のバイトは
//!   そのまま。0x80 以上の一バイトの文字には小文字が無いので、変わるのは ASCII だけ。
//! - CharLowerA・CharLowerBuffA (と Upper) の文字列は、終わりの 0 も含めて 932 の列として読み (変換できない組と終わりの
//!   先頭のバイトは U+30FB。先頭のバイトと終わりの 0 も一つの組で U+30FB)、小文字にして 932 へ戻し、元の長さ (終わりの
//!   0 を含む) で切る。`a` 82 0 は `A` 81 45 (終わりの 0 を上書きする)、1 バイトの文字列の先頭のバイトは 81 45 の前半の
//!   0x81 になる (guest/charlower.ja-golden・charupper.ja-golden の str.lead_end と as)。

pub mod calls;
#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use sake_kernel32_core::codepage::cp932::{self, Encoded, Invalid};
use sake_kernel32_core::codepage::{CP932_INFO, CodePage, encode_into, western};
use sake_kernel32_core::ctype::{lower, upper};
use sake_num::{Absent, OrAbsent as _};

use crate::chartype::ansi_unit;

include!(concat!(env!("OUT_DIR"), "/oem_table.rs"));

/// 日本語の設定の一バイトの写しの性質: OEM と ANSI はそのまま、CharLowerA の一つの文字は ASCII の大文字だけを小文字にする
/// (日本語版 Windows 実機)。
#[cfg(any(test, kani))]
fn japanese_byte_maps_hold(mapping: Mapping, byte: u8) {
    // 写し方ごとに表を引くと、証明の式に同じ表が何度も載る (Kani が 6.9 GB 使った)。写し方も引数にして一度だけ引く。
    let wanted = match mapping {
        Mapping::Letter(letter) if byte.is_ascii() => u8::try_from(letter.apply(u16::from(byte))).ok(),
        Mapping::ToChar | Mapping::ToOem | Mapping::Letter(_) => Some(byte),
    };
    assert_eq!(map(CodePage::Japanese, mapping, byte), wanted);
}

/// 一バイトの写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// OEM から ANSI (OemToChar*)。
    ToChar,
    /// ANSI から OEM (CharToOem*)。
    ToOem,
    /// ANSI の小文字か大文字 (CharLower*・CharUpper*)。
    Letter(Letter),
}

/// 小文字か大文字か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letter {
    /// LCMAP_LOWERCASE (CharLower*)。
    Lower,
    /// LCMAP_UPPERCASE (CharUpper*)。
    Upper,
}

impl Letter {
    /// UTF-16 の一つの単位の写し。
    ///
    /// # 契約
    /// - 後: 小文字は LCMAP_LOWERCASE、大文字は LCMAP_UPPERCASE の写し @test(sake::translated guest::charlower::the_translated_run_matches_windows) @test(sake::guests charupper::the_default_host_matches_windows)
    #[must_use]
    pub fn apply(self, unit: u16) -> u16 {
        match self {
            Self::Lower => lower(unit),
            Self::Upper => upper(unit),
        }
    }
}

/// 日本語の設定の、文字の 932 の一バイト。
///
/// # 契約
/// - 拒む: 932 の一バイトで表せない文字なら `None`
/// - 後: 測った 932 の表のバイト @test(sake::translated guest::charlower::the_translated_run_matches_windows)
fn japanese_byte(unit: u16) -> Option<u8> {
    match cp932::encode(unit, false) {
        Encoded::One(byte) => Some(byte),
        Encoded::Two(_, _) | Encoded::Default => None,
    }
}

/// ANSI のバイトの小文字か大文字 (CharLowerA・CharUpperA の一つの文字)。
///
/// # 契約
/// - 拒む: 日本語の設定で、写した文字が一バイトで表せなければ `None`
/// - 後: バイトを文字へ読み、LCMAP_LOWERCASE か LCMAP_UPPERCASE で写し、変わればバイトへ戻したもの (変わらなければ元のバイト)。西欧の設定で写した文字が 1252 に無ければ元のバイト (µ の大文字 U+039C、guest/charupper.golden の a1.0x000000b0)。日本語の設定の先頭のバイトは元のバイト @test(sake::translated guest::charlower::the_translated_run_matches_windows) @test(sake::guests japan::charlower::the_japanese_host_matches_windows) @test(sake::guests japan::charupper::the_japanese_host_matches_windows)
#[must_use]
pub fn letter_byte(pages: CodePage, letter: Letter, byte: u8) -> Option<u8> {
    let Some(unit) = ansi_unit(pages, byte) else { return Some(byte) };
    let mapped = letter.apply(unit);
    if mapped == unit {
        return Some(byte);
    }
    match pages {
        CodePage::Western => Some(western(mapped).absent(Absent::NotFound, byte)),
        CodePage::Japanese => japanese_byte(mapped),
    }
}

/// 一バイトの写し。
///
/// # 契約
/// - 拒む: 小文字が一バイトで表せなければ `None`
/// - 後: 西欧の設定の OEM は実機の表の値。日本語の設定の OEM はそのままのバイト。小文字と大文字は `letter_byte` @test(sake::translated guest::oemchar::the_translated_run_matches_windows) @test(sake::translated guest::charlower::the_translated_run_matches_windows) @test(sake::guests japan::oemchar::the_japanese_host_matches_windows)
#[must_use]
pub fn map(pages: CodePage, mapping: Mapping, byte: u8) -> Option<u8> {
    let table = match (mapping, pages) {
        (Mapping::Letter(letter), _) => return letter_byte(pages, letter, byte),
        (Mapping::ToChar | Mapping::ToOem, CodePage::Japanese) => return Some(byte),
        (Mapping::ToChar, CodePage::Western) => &OEM_TO_CHAR,
        (Mapping::ToOem, CodePage::Western) => &CHAR_TO_OEM,
    };
    table.get(usize::from(byte)).copied()
}

/// 日本語の設定の、932 の文字列の小文字か大文字 (終わりの 0 も列の一つの文字として読む)。
///
/// # 契約
/// - 後: 終わりの 0 も含めて 932 の列として読み (変換できない組は U+30FB、先頭のバイトと終わりの 0 も一つの組)、`letter` で写して 932 へ戻し (似た文字への置き換えあり)、元の長さで切ったバイト @test(sake::guests japan::charlower::the_japanese_host_matches_windows) @test(sake::guests japan::charupper::the_japanese_host_matches_windows)
fn japanese_letters(bytes: &[u8], letter: Letter) -> Vec<u8> {
    let decoded = match cp932::decode(bytes, Invalid::Replace) {
        Ok(units) => units,
        // Replace は変換できない組を U+30FB にするので、失敗を返さない。
        Err(_invalid) => Vec::new(),
    };
    let units: Vec<u16> = decoded.into_iter().map(|unit| letter.apply(unit)).collect();
    let [default, _] = CP932_INFO.default_char;
    let mut out = encode_into(&units, CodePage::Japanese, true, default, None).bytes.into_vec();
    out.truncate(bytes.len());
    out
}
