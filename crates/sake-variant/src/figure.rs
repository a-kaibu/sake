//! 旗で変わる数の綴りと、真偽の値の綴り。
//!
//! Windows 実機 (guest/varbstr.golden) で測った。旗は、ロケールの文字を引く番号 (LCTYPE) にそのまま足される。
//! - 小数点は LOCALE_SDECIMAL (0xE)、小数点の前の 0 を書くかは LOCALE_ILZERO (0x12) に旗を足した番号で引く。引けた文字列の始めの
//!   文字だけを使い、引けないか四文字に収まらなければ `.` と「書く」。旗 1 なら桁の区切り (`,`)、0x10 なら時刻の区切り (`:`)。
//! - 旗の 0x00FF0000 と 0xC0000000 は引く番号に入らず、0x2F000000 のどれかが在れば引けない。
//! - 下の 16 ビットの全ての旗を測り、`.` と「書く」でない番号は下の表だけだった。

#[cfg(kani)]
mod proofs;

use crate::locale::Locale;

/// 在れば文字を引けない旗。
const UNKNOWN: u32 = 0x2F00_0000;
/// LOCALE_SDECIMAL。
const DECIMAL: u16 = 0xE;
/// LOCALE_ILZERO。
const LEADING: u16 = 0x12;

/// 番号 `kind` に旗 `flags` を足した番号。
///
/// # 契約
/// - 拒む: 引けない旗が在れば `None`
/// - 後: `kind` のビットは全て残る @kani(oleaut_figure_flags)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを足すだけ)
#[flux_rs::spec(fn(u16, u32) -> Option<u16>)]
const fn asked(kind: u16, flags: u32) -> Option<u16> {
    let [low, high, ..] = flags.to_le_bytes();
    if flags & UNKNOWN == 0 { Some(kind | u16::from_le_bytes([low, high])) } else { None }
}

/// 小数点の文字。
///
/// # 契約
/// - 後: 旗が 0 なら `.` @kani(oleaut_figure_flags) @test(sake::guests varbstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(Locale, u32) -> char)]
const fn point(locale: Locale, flags: u32) -> char {
    let Some(kind) = asked(DECIMAL, flags) else { return '.' };
    match (locale, kind) {
        (_, 0xF) => ',',
        (_, 0x1E) => ':',
        // 11 月と 12 月、午前と午後の名前。
        (Locale::English, 0x4E) => 'N',
        (Locale::English, 0x4F) => 'D',
        (Locale::English, 0x7E) => 'a',
        (Locale::English, 0x7F) => 'p',
        // 金曜日と土曜日、7 月と 8 月、10 の位が 1 の月、午前と午後の名前。
        (Locale::Japanese, 0x2E) => '金',
        (Locale::Japanese, 0x2F) => '土',
        (Locale::Japanese, 0x3E) => '7',
        (Locale::Japanese, 0x3F) => '8',
        (Locale::Japanese, 0x4E | 0x4F) => '1',
        (Locale::Japanese, 0x7E | 0x7F) => '午',
        _ => '.',
    }
}

/// 小数点の前の 0 を書かないか。
///
/// # 契約
/// - 後: 旗が 0 なら書く @kani(oleaut_figure_flags) @test(sake::guests varbstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(Locale, u32) -> bool)]
const fn bare(locale: Locale, flags: u32) -> bool {
    matches!(
        (locale, asked(LEADING, flags)),
        (_, Some(0x13 | 0x1B | 0x57 | 0x5E)) | (Locale::English, Some(0x53 | 0x1012)) | (Locale::Japanese, Some(0x1A))
    )
}

/// 小数点が `.` の綴り `text` の、旗 `flags` での綴り。
///
/// # 契約
/// - 後: 小数点が無ければ元のまま @test(sake::guests varbstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(&str, Locale, u32) -> String)]
#[must_use]
pub fn styled(text: &str, locale: Locale, flags: u32) -> String {
    let Some((whole, fraction)) = text.split_once('.') else { return text.to_owned() };
    let whole = match whole {
        "0" if bare(locale, flags) => "",
        "-0" if bare(locale, flags) => "-",
        _ => whole,
    };
    format!("{whole}{}{fraction}", point(locale, flags))
}

/// 真偽の値 `value` の綴り。
///
/// # 契約
/// - 後: 下の 16 ビットが 0 なら False、他は True @kani(oleaut_truth_spells) @test(sake::guests varbstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> &str)]
#[must_use]
pub const fn truth(value: u32) -> &'static str {
    if value.trailing_zeros() >= 16 { "False" } else { "True" }
}
