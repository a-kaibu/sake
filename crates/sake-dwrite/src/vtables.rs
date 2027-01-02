//! インターフェイスの仮想関数の表。並びは dwrite.h から dwrite_3.h の宣言の順。
//!
//! 版の違うインターフェイスは同じポインタで答える (Windows 実機 guest/dwfactory.golden・dwformat.golden・dwparams.golden の query) ので、
//! 表は最も新しい版の一つだけを置く。実装していない方法は、呼ばれたら実装していない import として止まる。

use super::api::owners;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use super::collection::system;
use sake_dwrite_core::giving::Give;
use sake_dwrite_core::giving::factory::FaceOfFiles;
use super::family::givers;
use sake_dwrite_core::factory::system::{CreateTextFormat, GetSystemFontCollection, GetSystemFontCollection3, GetSystemFontCollectionByModel};
use super::face::colors;
use sake_dwrite_core::color::{translate_color_glyph_run, translate_color_glyph_run_4};
use super::factory::makers;
use sake_dwrite_core::factory::makers::{CreateCustom, CreateMonitorRenderingParams, CreateRenderingParams, Downsampled, First, Gray, Grid};
use sake_dwrite_core::factory::substitution::CreateNumberSubstitution;
use sake_dwrite_core::factory::makers::{CreateTextAnalyzer, GetGdiInterop, GetSystemFontFallback};
use super::params::rendering;
use sake_dwrite_core::rendering::{get_clear_type_level, get_enhanced_contrast, get_gamma, get_grayscale_enhanced_contrast, get_grid_fit_mode, get_pixel_geometry, get_rendering_mode, get_rendering_mode_1};
use sake_dwrite_core::touching::Touching;
use sake_dwrite_core::format::{GetFontCollection, GetTrimming, SetTrimming, get_font_fallback, get_automatic_font_axes, get_flow_direction, get_font_axis_value_count, get_font_family_name, get_font_family_name_length, get_font_size, get_font_stretch, get_font_style, get_font_weight, get_incremental_tab_stop, get_last_line_wrapping, get_line_spacing, get_line_spacing_2, get_locale_name, get_locale_name_length, get_optical_alignment, get_paragraph_alignment, get_reading_direction, get_text_alignment, get_vertical_glyph_orientation, get_word_wrapping, set_automatic_font_axes, set_flow_direction, set_font_fallback, set_incremental_tab_stop, set_last_line_wrapping, set_line_spacing, set_line_spacing_2, set_optical_alignment, set_paragraph_alignment, set_reading_direction, set_text_alignment, set_vertical_glyph_orientation, set_word_wrapping};
use super::text::{formats, memory};
use super::textlayout::made_layouts;
use sake_dwrite_core::factory::layouts::{CreateEllipsisTrimmingSign, CreateGdiCompatibleTextLayout, CreateTextLayout};
use sake_dwrite_core::measuring::{DrawSign, GetSignMetrics, GetSignOverhang};
use sake_dwrite_core::sign::get_break_conditions;
use super::measuring::measurer;
use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};

/// IDWriteFactory から IDWriteFactory7。
pub static IDWRITEFACTORY7: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFactory7",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFactory::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::GetSystemFontCollection", step(system) GetSystemFontCollection)),
        Slot::Missing("IDWriteFactory::CreateCustomFontCollection"),
        Slot::Missing("IDWriteFactory::RegisterFontCollectionLoader"),
        Slot::Missing("IDWriteFactory::UnregisterFontCollectionLoader"),
        Slot::Missing("IDWriteFactory::CreateFontFileReference"),
        Slot::Missing("IDWriteFactory::CreateCustomFontFileReference"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateFontFace", step(givers) Give<FaceOfFiles>)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateRenderingParams", step(makers) CreateRenderingParams)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateMonitorRenderingParams", step(makers) CreateMonitorRenderingParams)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateCustomRenderingParams", step(makers) CreateCustom<First>)),
        Slot::Missing("IDWriteFactory::RegisterFontFileLoader"),
        Slot::Missing("IDWriteFactory::UnregisterFontFileLoader"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateTextFormat", step(system) CreateTextFormat)),
        Slot::Missing("IDWriteFactory::CreateTypography"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::GetGdiInterop", step(makers) GetGdiInterop)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateTextLayout", step(made_layouts) CreateTextLayout)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateGdiCompatibleTextLayout", step(made_layouts) CreateGdiCompatibleTextLayout)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateEllipsisTrimmingSign", step(made_layouts) CreateEllipsisTrimmingSign)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateTextAnalyzer", step(makers) CreateTextAnalyzer)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::CreateNumberSubstitution", step(makers) CreateNumberSubstitution)),
        Slot::Missing("IDWriteFactory::CreateGlyphRunAnalysis"),
        Slot::Missing("IDWriteFactory::GetEudcFontCollection"),
        Slot::Api(api!(Dwrite, "IDWriteFactory1::CreateCustomRenderingParams", step(makers) CreateCustom<Gray>)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::GetSystemFontFallback", step(makers) GetSystemFontFallback)),
        Slot::Missing("IDWriteFactory::CreateFontFallbackBuilder"),
        Slot::Api(api!(Dwrite, "IDWriteFactory::TranslateColorGlyphRun", pure(colors) translate_color_glyph_run)),
        Slot::Api(api!(Dwrite, "IDWriteFactory2::CreateCustomRenderingParams", step(makers) CreateCustom<Grid>)),
        Slot::Missing("IDWriteFactory2::CreateGlyphRunAnalysis"),
        Slot::Missing("IDWriteFactory3::CreateGlyphRunAnalysis"),
        Slot::Api(api!(Dwrite, "IDWriteFactory3::CreateCustomRenderingParams", step(makers) CreateCustom<Downsampled>)),
        Slot::Missing("IDWriteFactory3::CreateFontFaceReferenceFromFile"),
        Slot::Missing("IDWriteFactory::CreateFontFaceReference"),
        Slot::Missing("IDWriteFactory::GetSystemFontSet"),
        Slot::Missing("IDWriteFactory::CreateFontSetBuilder"),
        Slot::Missing("IDWriteFactory::CreateFontCollectionFromFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFactory3::GetSystemFontCollection", step(system) GetSystemFontCollection3)),
        Slot::Missing("IDWriteFactory::GetFontDownloadQueue"),
        Slot::Api(api!(Dwrite, "IDWriteFactory4::TranslateColorGlyphRun", pure(colors) translate_color_glyph_run_4)),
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
        Slot::Api(api!(Dwrite, "IDWriteFactory6::GetSystemFontCollection", step(system) GetSystemFontCollectionByModel)),
        Slot::Missing("IDWriteFactory6::CreateFontCollectionFromFontSet"),
        Slot::Missing("IDWriteFactory6::CreateFontSetBuilder"),
        Slot::Missing("IDWriteFactory6::CreateTextFormat"),
        Slot::Missing("IDWriteFactory7::GetSystemFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFactory7::GetSystemFontCollection", step(system) GetSystemFontCollectionByModel)),
    ],
};

/// IDWriteTextFormat から IDWriteTextFormat3。
pub static IDWRITETEXTFORMAT3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextFormat3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetTextAlignment", pure(formats) set_text_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetParagraphAlignment", pure(formats) set_paragraph_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetWordWrapping", pure(formats) set_word_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetReadingDirection", pure(formats) set_reading_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetFlowDirection", pure(formats) set_flow_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetIncrementalTabStop", pure(formats) set_incremental_tab_stop)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetTrimming", step(memory) Touching<SetTrimming>)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetLineSpacing", pure(formats) set_line_spacing)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetTextAlignment", pure(formats) get_text_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetParagraphAlignment", pure(formats) get_paragraph_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetWordWrapping", pure(formats) get_word_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetReadingDirection", pure(formats) get_reading_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFlowDirection", pure(formats) get_flow_direction)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetIncrementalTabStop", pure(formats) get_incremental_tab_stop)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetTrimming", step(memory) Touching<GetTrimming>)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLineSpacing", pure(memory) get_line_spacing)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontCollection", step(memory) Touching<GetFontCollection>)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFamilyNameLength", pure(formats) get_font_family_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFamilyName", pure(memory) get_font_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontWeight", pure(formats) get_font_weight)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontStyle", pure(formats) get_font_style)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontStretch", pure(formats) get_font_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontSize", pure(formats) get_font_size)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLocaleNameLength", pure(formats) get_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLocaleName", pure(memory) get_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetVerticalGlyphOrientation", pure(formats) set_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetVerticalGlyphOrientation", pure(formats) get_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetLastLineWrapping", pure(formats) set_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLastLineWrapping", pure(formats) get_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetOpticalAlignment", pure(formats) set_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetOpticalAlignment", pure(formats) get_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetFontFallback", pure(formats) set_font_fallback)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFallback", pure(memory) get_font_fallback)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::SetLineSpacing", pure(memory) set_line_spacing_2)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::GetLineSpacing", pure(memory) get_line_spacing_2)),
        Slot::Missing("IDWriteTextFormat::SetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontAxisValueCount", pure(formats) get_font_axis_value_count)),
        Slot::Missing("IDWriteTextFormat::GetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetAutomaticFontAxes", pure(formats) get_automatic_font_axes)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetAutomaticFontAxes", pure(formats) set_automatic_font_axes)),
    ],
};

/// IDWriteRenderingParams から IDWriteRenderingParams3。
pub static IDWRITERENDERINGPARAMS3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteRenderingParams3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGamma", pure(rendering) get_gamma)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetEnhancedContrast", pure(rendering) get_enhanced_contrast)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetClearTypeLevel", pure(rendering) get_clear_type_level)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetPixelGeometry", pure(rendering) get_pixel_geometry)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetRenderingMode", pure(rendering) get_rendering_mode)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGrayscaleEnhancedContrast", pure(rendering) get_grayscale_enhanced_contrast)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetGridFitMode", pure(rendering) get_grid_fit_mode)),
        Slot::Api(api!(Dwrite, "IDWriteRenderingParams::GetRenderingMode1", pure(rendering) get_rendering_mode_1)),
    ],
};

/// IDWriteNumberSubstitution。
pub static IDWRITENUMBERSUBSTITUTION: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteNumberSubstitution",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteNumberSubstitution::Release", step(owners) Release)),
    ],
};

/// IDWriteFactory::CreateEllipsisTrimmingSign の IDWriteInlineObject。
pub static IDWRITEINLINEOBJECT: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteInlineObject",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::Draw", step(measurer) DrawSign)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::GetMetrics", step(measurer) GetSignMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::GetOverhangMetrics", step(measurer) GetSignOverhang)),
        Slot::Api(api!(Dwrite, "IDWriteInlineObject::GetBreakConditions", pure(measurer) get_break_conditions)),
    ],
};

/// IDWriteFactory の IUnknown。
pub static IDWRITEFACTORY_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFactoryUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFactory::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFactory::Release", step(owners) Release)),
    ],
};

/// IDWriteTextFormat の IUnknown。
pub static IDWRITETEXTFORMAT_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextFormatUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::Release", step(owners) Release)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 26] = [
    &IDWRITEFACTORY7,
    &IDWRITETEXTFORMAT3,
    &IDWRITERENDERINGPARAMS3,
    &IDWRITENUMBERSUBSTITUTION,
    &super::interop::IDWRITEGDIINTEROP1,
    &IDWRITEFACTORY_UNKNOWN,
    &IDWRITEINLINEOBJECT,
    &IDWRITETEXTFORMAT_UNKNOWN,
    &super::layoutvtables::IDWRITETEXTLAYOUT4,
    &super::layoutvtables::IDWRITETEXTLAYOUT_UNKNOWN,
    &super::fontvtables::IDWRITEFONTCOLLECTION3,
    &super::fontvtables::IDWRITEFONTFAMILY2,
    &super::fontvtables::IDWRITEFONTLIST2,
    &super::fontvtables::IDWRITEFONT3,
    &super::fontvtables::IDWRITEFONTFACE7,
    &super::fontvtables::IDWRITEFONTFACEREFERENCE,
    &super::fontvtables::IDWRITEFONTFILE,
    &super::fontvtables::IDWRITELOCALFONTFILELOADER,
    &super::fontvtables::IDWRITELOCALIZEDSTRINGS,
    &super::fontvtables::IDWRITEFONTFAMILY_UNKNOWN,
    &super::fontvtables::IDWRITELOCALIZEDSTRINGS_UNKNOWN,
    &super::fontvtables::IDWRITELOCALFONTFILELOADER_UNKNOWN,
    &super::fontvtables::IDWRITEFONTFALLBACK1,
    &super::fontvtables::IDWRITEFONTFALLBACK_UNKNOWN,
    &super::analyzer::IDWRITETEXTANALYZER2,
    &super::analyzer::IDWRITETEXTANALYZER_UNKNOWN,
];
