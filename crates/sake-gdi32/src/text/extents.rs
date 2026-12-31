//! UTF-16 の文字列の幅と高さの関数の表 ([`sake_gdi32_core::textspan`])。

use sake::win::api::{Api, api};
use sake_gdi32_core::textspan;

use super::tables::lettered;

/// 文字列の寸法の W の関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "GetTextExtentPointW", pure(lettered) textspan::get_text_extent_point32_w),
    api!(Gdi32, "GetTextExtentPoint32W", pure(lettered) textspan::get_text_extent_point32_w),
    api!(Gdi32, "GetTextExtentExPointW", pure(lettered) textspan::get_text_extent_ex_point_w),
];
