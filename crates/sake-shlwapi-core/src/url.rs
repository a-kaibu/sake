//! URL の関数の規則 (純な関数)。文字は UTF-16 の単位で、A の関数は既定の ANSI コードページから変えて同じ規則を通す。
//!
//! 位置は全て単位の列の中の番号で、答えの列は [`Span`] (元の列の範囲) か、元の列と足す字から作る。

use core::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};

/// `:`。
const COLON: u16 = 0x3A;
/// `/`。
const SLASH: u16 = 0x2F;
/// `\`。
const BACK: u16 = 0x5C;
/// `?`。
const QUESTION: u16 = 0x3F;
/// `#`。
const SHARP: u16 = 0x23;
/// `@`。
const AT: u16 = 0x40;
/// `.`。
const DOT: u16 = 0x2E;
/// `|`。
const BAR: u16 = 0x7C;
/// ファイルの名前から除く要素の始め (U+0008 と `|`)。
const MARKED: [u16; 2] = [0x08, BAR];
/// URL_APPLY_DEFAULT。
const DEFAULT: u32 = 1;
/// URL_APPLY_GUESSSCHEME。
const GUESS_SCHEME: u32 = 2;
/// URL_APPLY_GUESSFILE。
const GUESS_FILE: u32 = 4;
/// URL_APPLY_FORCEAPPLY。
const FORCE: u32 = 8;

/// 区切りの `/` か `\` か。
///
/// # 契約
/// - 後: 二つのどちらかなら真 @kani(url_units)
#[must_use]
pub const fn is_slash(unit: u16) -> bool {
    unit == SLASH || unit == BACK
}

/// スキームに使える文字 (英数字と `+`・`-`・`.`) か。
///
/// # 契約
/// - 後: ASCII の英数字と三つの記号なら真 @kani(url_units) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
#[must_use]
pub const fn in_scheme(unit: u16) -> bool {
    matches!(unit, 0x2B | 0x2D | 0x2E | 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A)
}

/// ドライブの文字 (ASCII と U+00C0 から U+00FF の英字) か。
///
/// # 契約
/// - 後: 英字なら真 (U+00D7 と U+00F7 は記号) @kani(url_units) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
#[must_use]
pub const fn is_drive_letter(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5A | 0x61..=0x7A | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0xFF)
}

/// ファイルの名前の文字 `unit` の書き方。
///
/// # 契約
/// - 後: タブと改行は書かず、`\` は `/`、他の制御文字・空白・`"#%&<>?[]^`{|}`・U+007F から U+00FF は `%` と 16 進、他はそのまま @kani(url_units) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
#[must_use]
pub const fn spelled(unit: u16) -> Spelled {
    let [byte, _] = unit.to_le_bytes();
    match unit {
        0x09 | 0x0A | 0x0D => Spelled::Dropped,
        BACK => Spelled::Plain(SLASH),
        0x00..=0x20 | 0x22 | 0x23 | 0x25 | 0x26 | 0x3C | 0x3E | 0x3F | 0x5B | 0x5D | 0x5E | 0x60 | 0x7B..=0x7D | 0x7F..=0xFF => Spelled::Percent(byte),
        _ => Spelled::Plain(unit),
    }
}

/// `text` の `at` 番目の単位。
///
/// # 契約
/// - 拒む: 列の外は `None`
/// - 後: その単位 @kani(url_scheme_ends)
fn unit_at(text: &[u16], at: usize) -> Option<u16> {
    text.get(at).copied()
}

/// `text` の `from` から `to` の前までで、初めて `wanted` を満たす位置 (無ければ `to`)。
///
/// # 契約
/// - 後: `from` 以上 `to` 以下 (`from` が `to` より後ろなら `to`) で、その前に満たす単位は無い @kani(url_part_spans)
fn find(text: &[u16], from: usize, to: usize, wanted: fn(u16) -> bool) -> usize {
    let mut at = from;
    while at < to {
        if unit_at(text, at).is_some_and(wanted) {
            return at;
        }
        at = at.saturating_add(1);
    }
    to
}

/// スキームの長さ (`:` の位置)。
///
/// # 契約
/// - 拒む: 初めの `:` の前が 2 字より短いか、[`in_scheme`] でない文字を含めば `None`
/// - 後: 初めの `:` の位置 @kani(url_scheme_ends) @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid)
#[must_use]
pub fn scheme_end(url: &[u16]) -> Option<usize> {
    let end = find(url, 0, url.len(), |unit| !in_scheme(unit));
    (end >= 2 && unit_at(url, end) == Some(COLON)).then_some(end)
}

/// 列 `text` が、大小を区別せずに ASCII の列 `word` で始まるか。
///
/// # 契約
/// - 後: 初めの `word` の長さの単位が、ASCII の大小の他は同じなら真 @kani(url_words)
#[must_use]
pub fn starts_with(text: &[u16], word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut at = 0usize;
    while let Some(&byte) = bytes.get(at) {
        let same = unit_at(text, at).and_then(|unit| u8::try_from(unit).ok()).is_some_and(|unit| unit.eq_ignore_ascii_case(&byte));
        if !same {
            return false;
        }
        at = at.saturating_add(1);
    }
    true
}

/// スキームの列 `scheme` の種類。
///
/// # 契約
/// - 後: 大小を区別せず、名前の表の種類 @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
#[must_use]
pub fn kind_of(scheme: &[u16]) -> Kind {
    let is = |word: &str| scheme.len() == word.len() && starts_with(scheme, word);
    if is("file") {
        Kind::File
    } else if ["ftp", "gopher", "http", "https", "news", "nntp", "snews", "telnet"].into_iter().any(is) {
        Kind::Hosted
    } else if ["about", "javascript", "knownfolder", "mailto", "shell", "vbscript"].into_iter().any(is) {
        Kind::Opaque
    } else {
        Kind::Other
    }
}

/// `at` の位置から、ドライブの文字と `:`、または区切りの他の文字と `|` が並ぶか。
///
/// # 契約
/// - 後: 次が `|` なら区切りの他のどの文字でも真 (guest/urlchars.h の `file-bar`・`unc-bar`)、次が `:` なら [`is_drive_letter`] のとき真 @kani(url_drives) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
#[must_use]
pub fn is_drive(text: &[u16], at: usize) -> bool {
    let Some(unit) = unit_at(text, at) else { return false };
    match unit_at(text, at.saturating_add(1)) {
        Some(BAR) => !is_slash(unit),
        Some(COLON) => is_drive_letter(unit),
        _ => false,
    }
}

mod parting;
pub use self::parting::{part, authority, applied, is_file, fragment, ends_with_dots};
mod spelling;
pub use self::spelling::{file_url, percent, part_text, applied_text};
mod kinds;
pub mod calls;
pub use self::kinds::{Span, Part, Refusal, Kind, Applied, Spelled};
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
