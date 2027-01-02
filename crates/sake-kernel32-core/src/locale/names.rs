//! 列挙される地域と、その値の表。
//!
//! EnumSystemLocalesEx(LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL) が列挙する地域の名前と、その GetLocaleInfoEx の値
//! (guest/localesex.golden の loc.* の行から build/localenames.rs が作る表。Windows 実機の順) と、LOCALE_ALTERNATE_SORTS が列挙する
//! 並べ方だけが違う地域の名前 (guest/localealt.golden)、既定の地域の全ての種類の答え
//! (guest/localedef.golden)。

/// 地域の種類 (呼び戻しへ渡す旗)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 国の無い地域 (LOCALE_WINDOWS | LOCALE_NEUTRALDATA)。
    Neutral,
    /// 国のある地域と不変の地域 (LOCALE_WINDOWS | LOCALE_SPECIFICDATA)。
    Specific,
}

/// 一つの地域。
#[derive(Debug)]
pub struct Named {
    /// 地域の名前。
    pub name: &'static str,
    /// 種類。
    pub kind: Kind,
    /// [`super::TYPES`] の順の GetLocaleInfoEx の値。
    pub values: [&'static str; 9],
}

include!(concat!(env!("OUT_DIR"), "/locale_names_table.rs"));
include!(concat!(env!("OUT_DIR"), "/locale_alternates_table.rs"));
include!(concat!(env!("OUT_DIR"), "/locale_neutrals_table.rs"));

/// 既定の地域 (ja-JP・en-US) の一つの種類の GetLocaleInfoEx の答え (guest/localedef.golden から build/localenames.rs が作る)。
#[derive(Debug)]
pub struct Defaulted {
    /// 地域の名前。
    pub name: &'static str,
    /// 種類 (LOCALE_RETURN_NUMBER を除く)。
    pub lctype: u32,
    /// 文字列の値。ERROR_INVALID_FLAGS なら `None`。
    pub text: Option<&'static str>,
    /// LOCALE_RETURN_NUMBER を足した答えの数。ERROR_INVALID_FLAGS なら `None`。
    pub number: Option<u32>,
}

include!(concat!(env!("OUT_DIR"), "/locale_defaults_table.rs"));

/// 名前の区切りを `-` に揃えたバイト。
///
/// # 契約
/// - 後: `_` は `-`、他はそのまま @test(sake::guests dwlocale::the_default_host_matches_windows)
#[flux_rs::sig(fn(u8) -> u8{v: v != 0x5F})]
#[must_use]
pub const fn joint(byte: u8) -> u8 {
    if byte == 0x5F { 0x2D } else { byte }
}

/// 名前 `key` (UTF-16) が表 (EnumSystemLocalesEx の列挙。並べ方だけが違う地域を含む) にあるか。`-` と `_` は同じ区切りとして比べる。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに、表のどれかと同じなら真 @test(sake::guests dwlocale::the_default_host_matches_windows)
#[must_use]
pub fn is_listed(key: &[u16]) -> bool {
    let same = |name: &str| name.len() == key.len() && name.bytes().zip(key).all(|(known, unit)| u8::try_from(*unit).is_ok_and(|unit| joint(known).eq_ignore_ascii_case(&joint(unit))));
    NAMED.iter().any(|named| same(named.name)) || ALTERNATES.iter().any(|&(name, _)| same(name))
}
