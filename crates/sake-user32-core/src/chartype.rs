//! 文字の種類と、ANSI の一バイトの文字の読み方。
//!
//! Windows 実機 (guest/chartype.golden は 1252、guest/chartype.ja-golden は日本語版の 932) で測った規則:
//! - 種類は CT_CTYPE1 の印 (C1_ALPHA・C1_DIGIT・C1_UPPER・C1_LOWER) と同じ。仮名 (CT_CTYPE3 の C3_KATAKANA・C3_HIRAGANA) だけは
//!   C1_ALPHA があっても英字と数えない。
//! - A は下位のバイトを ANSI コードページの一バイトの文字に読んで引く。932 の先頭のバイトはどれでもない (932 で真になるのは
//!   ASCII だけ)。W は下位の語を引く。
//! - 答えは 0 か 1 で、最後のエラーは変えない。

pub mod calls;
#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use sake_kernel32_core::codepage::cp932::{self, Invalid};
use sake_kernel32_core::codepage::{CodePage, western_unit};
use sake_kernel32_core::ctype::{C3_HIRAGANA, C3_KATAKANA, ctype1, ctype3};

/// CT_CTYPE1 の C1_UPPER。
const C1_UPPER: u16 = 0x1;
/// CT_CTYPE1 の C1_LOWER。
const C1_LOWER: u16 = 0x2;
/// CT_CTYPE1 の C1_DIGIT。
const C1_DIGIT: u16 = 0x4;
/// CT_CTYPE1 の C1_ALPHA。
const C1_ALPHA: u16 = 0x100;

/// CT_CTYPE1 の印 `kind` と CT_CTYPE3 の印 `script` の字に、印 `wanted` のどれかがあるか。
///
/// # 契約
/// - 後: どれかがあれば真。仮名の C1_ALPHA は無いものとする @kani(user_char_kinds)
const fn counts(kind: u16, script: u16, wanted: u16) -> bool {
    let kana = script & (C3_KATAKANA | C3_HIRAGANA) != 0;
    let kind = if kana { kind & !C1_ALPHA } else { kind };
    kind & wanted != 0
}

/// 単位 `unit` に、CT_CTYPE1 の印 `wanted` のどれかがあるか (仮名は英字と数えない)。
fn is_kind(unit: u16, wanted: u16) -> bool {
    counts(ctype1(unit), ctype3(unit), wanted)
}

/// ANSI コードページの一バイトの文字。
///
/// # 契約
/// - 拒む: 日本語の設定で、932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 1252 か 932 の表の文字 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows) @test(only_lead_and_unassigned_bytes_are_not_letters)
#[must_use]
pub fn ansi_unit(pages: CodePage, byte: u8) -> Option<u16> {
    match pages {
        CodePage::Western => Some(western_unit(byte)),
        CodePage::Japanese if cp932::is_lead(byte) => None,
        CodePage::Japanese => match cp932::decode_one(byte, &[], Invalid::Fail) {
            Ok((unit, _)) => Some(unit),
            Err(cp932::Untranslatable) => None,
        },
    }
}
