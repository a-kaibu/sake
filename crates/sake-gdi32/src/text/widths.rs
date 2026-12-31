//! 文字の幅の関数の表 ([`sake_gdi32_core::charwidths`])。

use sake::win::api::{Api, api};
use sake_gdi32_core::charwidths;

use super::tables::lettered;

/// 文字の幅の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "GetCharWidthA", narrow pure(lettered) charwidths::get_char_width_a),
    api!(Gdi32, "GetCharWidthW", narrow pure(lettered) charwidths::get_char_width_w),
    api!(Gdi32, "GetCharWidth32A", narrow pure(lettered) charwidths::get_char_width_a),
    api!(Gdi32, "GetCharWidth32W", narrow pure(lettered) charwidths::get_char_width_w),
    api!(Gdi32, "GetCharWidthFloatA", narrow pure(lettered) charwidths::get_char_width_float_a),
    api!(Gdi32, "GetCharWidthFloatW", narrow pure(lettered) charwidths::get_char_width_float_w),
    api!(Gdi32, "GetCharWidthI", narrow pure(lettered) charwidths::get_char_width_i),
    api!(Gdi32, "GetCharABCWidthsA", narrow pure(lettered) charwidths::get_char_abc_widths_a),
    api!(Gdi32, "GetCharABCWidthsW", narrow pure(lettered) charwidths::get_char_abc_widths_w),
    api!(Gdi32, "GetCharABCWidthsFloatA", narrow pure(lettered) charwidths::get_char_abc_widths_float_a),
    api!(Gdi32, "GetCharABCWidthsFloatW", narrow pure(lettered) charwidths::get_char_abc_widths_float_w),
    api!(Gdi32, "GetCharABCWidthsI", narrow pure(lettered) charwidths::get_char_abc_widths_i),
];
