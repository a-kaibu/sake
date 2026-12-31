//! 選んだフォントの寸法・名前・性質の関数の表 ([`sake_gdi32_core::textmetrics`]・[`sake_gdi32_core::textface`]・
//! [`sake_gdi32_core::fontlanguage`])。

use sake::win::api::{Api, api};
use sake_gdi32_core::{fontlanguage, textface, textmetrics};

use super::tables::lettered;

/// 寸法・名前・性質の関数。
pub static APIS: [Api; 4] = [
    api!(Gdi32, "GetTextMetricsA", narrow pure(lettered) textmetrics::get_text_metrics_a),
    api!(Gdi32, "GetTextMetricsW", pure(lettered) textmetrics::get_text_metrics_w),
    api!(Gdi32, "GetTextFaceA", narrow pure(lettered) textface::get_text_face_a),
    api!(Gdi32, "GetFontLanguageInfo", narrow pure(lettered) fontlanguage::get_font_language_info),
];
