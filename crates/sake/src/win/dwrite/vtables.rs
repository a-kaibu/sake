//! インターフェイスの仮想関数の表。並びは dwrite.h から dwrite_3.h の宣言の順。
//!
//! 版の違うインターフェイスは同じポインタで答える (Windows 実機 guest/dwfactory.golden・dwformat.golden・dwparams.golden の query) ので、
//! 表は最も新しい版の一つだけを置く。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::api::{add_ref, query_interface, release};
use super::collection::{get_system_font_collection, get_system_font_collection_3, get_system_font_collection_6, get_system_font_collection_7};
use super::color::{translate_color_glyph_run, translate_color_glyph_run_4};
use super::factory::{create_custom_rendering_params, create_custom_rendering_params_1, create_custom_rendering_params_2, create_custom_rendering_params_3, create_monitor_rendering_params, create_number_substitution, create_rendering_params, create_text_format};
use super::mapchars::get_system_font_fallback;
use super::params::{get_clear_type_level, get_enhanced_contrast, get_gamma, get_grayscale_enhanced_contrast, get_grid_fit_mode, get_pixel_geometry, get_rendering_mode, get_rendering_mode_1};
use super::text::{get_automatic_font_axes, get_flow_direction, get_font_axis_value_count, get_font_collection, get_font_fallback, get_font_family_name, get_font_family_name_length, get_font_size, get_font_stretch, get_font_style, get_font_weight, get_incremental_tab_stop, get_last_line_wrapping, get_line_spacing, get_line_spacing_2, get_locale_name, get_locale_name_length, get_optical_alignment, get_paragraph_alignment, get_reading_direction, get_text_alignment, get_trimming, get_vertical_glyph_orientation, get_word_wrapping, set_automatic_font_axes, set_flow_direction, set_font_fallback, set_incremental_tab_stop, set_last_line_wrapping, set_line_spacing, set_line_spacing_2, set_optical_alignment, set_paragraph_alignment, set_reading_direction, set_text_alignment, set_trimming, set_vertical_glyph_orientation, set_word_wrapping};
use super::textlayout::{create_gdi_compatible_text_layout, create_text_layout};
use crate::win::api::{Api, Dll, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDWriteFactory から IDWriteFactory7。
pub static IDWRITEFACTORY7: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFactory7",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFactory::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::GetSystemFontCollection", typed get_system_font_collection)),
        Slot::Missing("IDWriteFactory::CreateCustomFontCollection"),
        Slot::Missing("IDWriteFactory::RegisterFontCollectionLoader"),
        Slot::Missing("IDWriteFactory::UnregisterFontCollectionLoader"),
        Slot::Missing("IDWriteFactory::CreateFontFileReference"),
        Slot::Missing("IDWriteFactory::CreateCustomFontFileReference"),
        Slot::Missing("IDWriteFactory::CreateFontFace"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateRenderingParams", typed create_rendering_params)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateMonitorRenderingParams", typed create_monitor_rendering_params)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateCustomRenderingParams", typed create_custom_rendering_params)),
        Slot::Missing("IDWriteFactory::RegisterFontFileLoader"),
        Slot::Missing("IDWriteFactory::UnregisterFontFileLoader"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateTextFormat", typed create_text_format)),
        Slot::Missing("IDWriteFactory::CreateTypography"),
        Slot::Missing("IDWriteFactory::GetGdiInterop"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateTextLayout", typed create_text_layout)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateGdiCompatibleTextLayout", typed create_gdi_compatible_text_layout)),
        Slot::Missing("IDWriteFactory::CreateEllipsisTrimmingSign"),
        Slot::Missing("IDWriteFactory::CreateTextAnalyzer"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateNumberSubstitution", typed create_number_substitution)),
        Slot::Missing("IDWriteFactory::CreateGlyphRunAnalysis"),
        Slot::Missing("IDWriteFactory::GetEudcFontCollection"),
        Slot::Api(api!(Dwrite, "IDWriteFactory1::CreateCustomRenderingParams", typed create_custom_rendering_params_1)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::GetSystemFontFallback", typed get_system_font_fallback)),
        Slot::Missing("IDWriteFactory::CreateFontFallbackBuilder"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::TranslateColorGlyphRun", typed translate_color_glyph_run)),
        Slot::Api(api!(Dwrite, "IDWriteFactory2::CreateCustomRenderingParams", typed create_custom_rendering_params_2)),
        Slot::Missing("IDWriteFactory2::CreateGlyphRunAnalysis"),
        Slot::Missing("IDWriteFactory3::CreateGlyphRunAnalysis"),
        Slot::Api(api!(Dwrite, "IDWriteFactory3::CreateCustomRenderingParams", typed create_custom_rendering_params_3)),
        Slot::Missing("IDWriteFactory3::CreateFontFaceReferenceFromFile"),
        Slot::Missing("IDWriteFactory::CreateFontFaceReference"),
        Slot::Missing("IDWriteFactory::GetSystemFontSet"),
        Slot::Missing("IDWriteFactory::CreateFontSetBuilder"),
        Slot::Missing("IDWriteFactory::CreateFontCollectionFromFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFactory3::GetSystemFontCollection", typed get_system_font_collection_3)),
        Slot::Missing("IDWriteFactory::GetFontDownloadQueue"),
        Slot::Api(api!(Dwrite, "IDWriteFactory4::TranslateColorGlyphRun", typed translate_color_glyph_run_4)),
        Slot::Missing("IDWriteFactory4::ComputeGlyphOriginsWithoutTransform"),
        Slot::Missing("IDWriteFactory::ComputeGlyphOrigins"),
        Slot::Missing("IDWriteFactory5::CreateFontSetBuilder"),
        Slot::Missing("IDWriteFactory::CreateInMemoryFontFileLoader"),
        Slot::Missing("IDWriteFactory::CreateHttpFontFileLoader"),
        Slot::Missing("IDWriteFactory::AnalyzeContainerType"),
        Slot::Missing("IDWriteFactory::UnpackFontFile"),
        Slot::Missing("IDWriteFactory6::CreateFontFaceReference"),
        Slot::Missing("IDWriteFactory::CreateFontResource"),
        Slot::Missing("IDWriteFactory6::GetSystemFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFactory6::GetSystemFontCollection", typed get_system_font_collection_6)),
        Slot::Missing("IDWriteFactory6::CreateFontCollectionFromFontSet"),
        Slot::Missing("IDWriteFactory6::CreateFontSetBuilder"),
        Slot::Missing("IDWriteFactory6::CreateTextFormat"),
        Slot::Missing("IDWriteFactory7::GetSystemFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFactory7::GetSystemFontCollection", typed get_system_font_collection_7)),
    ],
};

/// IDWriteTextFormat から IDWriteTextFormat3。
pub static IDWRITETEXTFORMAT3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextFormat3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetTextAlignment", typed set_text_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetParagraphAlignment", typed set_paragraph_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetWordWrapping", typed set_word_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetReadingDirection", typed set_reading_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetFlowDirection", typed set_flow_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetIncrementalTabStop", typed set_incremental_tab_stop)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetTrimming", typed set_trimming)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetLineSpacing", typed set_line_spacing)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetTextAlignment", typed get_text_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetParagraphAlignment", typed get_paragraph_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetWordWrapping", typed get_word_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetReadingDirection", typed get_reading_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFlowDirection", typed get_flow_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetIncrementalTabStop", typed get_incremental_tab_stop)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetTrimming", typed get_trimming)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLineSpacing", typed get_line_spacing)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontCollection", typed get_font_collection)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFamilyNameLength", typed get_font_family_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFamilyName", typed get_font_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontWeight", typed get_font_weight)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontStyle", typed get_font_style)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontStretch", typed get_font_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontSize", typed get_font_size)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLocaleNameLength", typed get_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLocaleName", typed get_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetVerticalGlyphOrientation", typed set_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetVerticalGlyphOrientation", typed get_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetLastLineWrapping", typed set_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLastLineWrapping", typed get_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetOpticalAlignment", typed set_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetOpticalAlignment", typed get_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetFontFallback", typed set_font_fallback)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFallback", typed get_font_fallback)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::SetLineSpacing", typed set_line_spacing_2)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::GetLineSpacing", typed get_line_spacing_2)),
        Slot::Missing("IDWriteTextFormat::SetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontAxisValueCount", typed get_font_axis_value_count)),
        Slot::Missing("IDWriteTextFormat::GetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetAutomaticFontAxes", typed get_automatic_font_axes)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetAutomaticFontAxes", typed set_automatic_font_axes)),
    ],
};

/// IDWriteRenderingParams から IDWriteRenderingParams3。
pub static IDWRITERENDERINGPARAMS3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteRenderingParams3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGamma", typed get_gamma)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetEnhancedContrast", typed get_enhanced_contrast)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetClearTypeLevel", typed get_clear_type_level)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetPixelGeometry", typed get_pixel_geometry)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetRenderingMode", typed get_rendering_mode)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGrayscaleEnhancedContrast", typed get_grayscale_enhanced_contrast)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGridFitMode", typed get_grid_fit_mode)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetRenderingMode1", typed get_rendering_mode_1)),
    ],
};

/// IDWriteNumberSubstitution。
pub static IDWRITENUMBERSUBSTITUTION: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteNumberSubstitution",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::Release", typed release)),
    ],
};

/// IDWriteFactory の IUnknown。
pub static IDWRITEFACTORY_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFactoryUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFactory::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::Release", typed release)),
    ],
};

/// IDWriteTextFormat の IUnknown。
pub static IDWRITETEXTFORMAT_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextFormatUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::Release", typed release)),
    ],
};
