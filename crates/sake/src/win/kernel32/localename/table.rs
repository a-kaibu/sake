//! EnumSystemLocalesEx(LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL) が列挙する地域の名前と、その GetLocaleInfoEx の値
//! (guest/localesex.golden の loc.* の行から build/localenames.rs が作る表。Windows 実機の順) と、LOCALE_ALTERNATE_SORTS が列挙する
//! 並べ方だけが違う地域の名前 (guest/localealt.golden)、既定の地域の全ての種類の答え
//! (guest/localedef.golden)。

/// 地域の種類 (呼び戻しへ渡す旗)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 国の無い地域 (LOCALE_WINDOWS | LOCALE_NEUTRALDATA)。
    Neutral,
    /// 国のある地域と不変の地域 (LOCALE_WINDOWS | LOCALE_SPECIFICDATA)。
    Specific,
}

/// 一つの地域。
#[derive(Debug)]
pub(super) struct Named {
    /// 地域の名前。
    pub(super) name: &'static str,
    /// 種類。
    pub(super) kind: Kind,
    /// [`super::TYPES`] の順の GetLocaleInfoEx の値。
    pub(super) values: [&'static str; 9],
}

include!(concat!(env!("OUT_DIR"), "/locale_names_table.rs"));
include!(concat!(env!("OUT_DIR"), "/locale_alternates_table.rs"));

/// 既定の地域 (ja-JP・en-US) の一つの種類の GetLocaleInfoEx の答え (guest/localedef.golden から build/localenames.rs が作る)。
#[derive(Debug)]
pub(super) struct Defaulted {
    /// 地域の名前。
    pub(super) name: &'static str,
    /// 種類 (LOCALE_RETURN_NUMBER を除く)。
    pub(super) lctype: u32,
    /// 文字列の値。ERROR_INVALID_FLAGS なら `None`。
    pub(super) text: Option<&'static str>,
    /// LOCALE_RETURN_NUMBER を足した答えの数。ERROR_INVALID_FLAGS なら `None`。
    pub(super) number: Option<u32>,
}

include!(concat!(env!("OUT_DIR"), "/locale_defaults_table.rs"));
