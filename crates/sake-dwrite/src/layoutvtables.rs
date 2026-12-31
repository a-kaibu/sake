//! IDWriteTextLayout の仮想関数の表。並びは dwrite.h から dwrite_3.h の宣言の順で、初めの 28 個は IDWriteTextFormat と同じ。
//!
//! 全ての版と形式の版を一つのポインタで答えるので、表は最も新しい版の一つだけを置く。

use super::api::owners;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use super::measuring::measurer;
use sake_dwrite_core::measuring::{DetermineMinWidth, Draw, GetClusterMetrics, GetLayoutMetrics, GetLayoutMetrics1, GetLineMetrics, GetLineMetrics1, GetOverhangMetrics, HitTestPoint, HitTestTextPosition, HitTestTextRange};
use sake_dwrite_core::format::{GetFontCollection, GetTrimming, SetTrimming, get_font_fallback, get_automatic_font_axes, get_flow_direction, get_font_axis_value_count, get_font_family_name, get_font_family_name_length, get_font_size, get_font_stretch, get_font_style, get_font_weight, get_incremental_tab_stop, get_last_line_wrapping, get_line_spacing, get_line_spacing_2, get_locale_name, get_locale_name_length, get_optical_alignment, get_paragraph_alignment, get_reading_direction, get_text_alignment, get_vertical_glyph_orientation, get_word_wrapping, set_automatic_font_axes, set_flow_direction, set_font_fallback, set_incremental_tab_stop, set_last_line_wrapping, set_line_spacing, set_line_spacing_2, set_optical_alignment, set_paragraph_alignment, set_reading_direction, set_text_alignment, set_vertical_glyph_orientation, set_word_wrapping};
use super::text::{formats, memory};
use super::textlayout::layouts;
use sake_dwrite_core::touching::Touching;
use sake_dwrite_core::layout::setters::calls::{GetCollection, GetEffect, GetInline, GetTypography, SetCollection, SetEffect, SetFamilyName, SetInline, SetLocaleName, SetSize, SetSpacing, SetStretch, SetStrikethrough, SetStyle, SetTypography, SetUnderline, SetWeight};
use sake_dwrite_core::layout::calls::{get_character_spacing, get_max_height, get_max_width, get_range_font_family_name, get_range_font_family_name_length, get_range_font_size, get_range_font_stretch, get_range_font_style, get_range_font_weight, get_range_locale_name, get_range_locale_name_length, get_range_strikethrough, get_range_underline, set_max_height, set_max_width};
use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};

/// IDWriteTextLayout から IDWriteTextLayout4。
pub static IDWRITETEXTLAYOUT4: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextLayout4",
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
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetMaxWidth", pure(layouts) set_max_width)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetMaxHeight", pure(layouts) set_max_height)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontCollection", step(layouts) Touching<SetCollection>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontFamilyName", step(layouts) Touching<SetFamilyName>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontWeight", step(layouts) Touching<SetWeight>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontStyle", step(layouts) Touching<SetStyle>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontStretch", step(layouts) Touching<SetStretch>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetFontSize", step(layouts) Touching<SetSize>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetUnderline", step(layouts) Touching<SetUnderline>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetStrikethrough", step(layouts) Touching<SetStrikethrough>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetDrawingEffect", step(layouts) Touching<SetEffect>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetInlineObject", step(layouts) Touching<SetInline>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetTypography", step(layouts) Touching<SetTypography>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::SetLocaleName", step(layouts) Touching<SetLocaleName>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetMaxWidth", pure(layouts) get_max_width)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetMaxHeight", pure(layouts) get_max_height)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontCollection", step(layouts) Touching<GetCollection>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontFamilyNameLength", pure(layouts) get_range_font_family_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontFamilyName", pure(layouts) get_range_font_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontWeight", pure(layouts) get_range_font_weight)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontStyle", pure(layouts) get_range_font_style)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontStretch", pure(layouts) get_range_font_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetFontSize", pure(layouts) get_range_font_size)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetUnderline", pure(layouts) get_range_underline)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetStrikethrough", pure(layouts) get_range_strikethrough)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetDrawingEffect", step(layouts) Touching<GetEffect>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetInlineObject", step(layouts) Touching<GetInline>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetTypography", step(layouts) Touching<GetTypography>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetLocaleNameLength", pure(layouts) get_range_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetLocaleName", pure(layouts) get_range_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::Draw", step(measurer) Draw)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetLineMetrics", step(measurer) GetLineMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetMetrics", step(measurer) GetLayoutMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetOverhangMetrics", step(measurer) GetOverhangMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::GetClusterMetrics", step(measurer) GetClusterMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::DetermineMinWidth", step(measurer) DetermineMinWidth)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::HitTestPoint", step(measurer) HitTestPoint)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::HitTestTextPosition", step(measurer) HitTestTextPosition)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout::HitTestTextRange", step(measurer) HitTestTextRange)),
        Slot::Missing("IDWriteTextLayout1::SetPairKerning"),
        Slot::Missing("IDWriteTextLayout1::GetPairKerning"),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout1::SetCharacterSpacing", step(layouts) Touching<SetSpacing>)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout1::GetCharacterSpacing", pure(layouts) get_character_spacing)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout2::GetMetrics", step(measurer) GetLayoutMetrics1)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetVerticalGlyphOrientation", pure(formats) set_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetVerticalGlyphOrientation", pure(formats) get_vertical_glyph_orientation)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetLastLineWrapping", pure(formats) set_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetLastLineWrapping", pure(formats) get_last_line_wrapping)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetOpticalAlignment", pure(formats) set_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetOpticalAlignment", pure(formats) get_optical_alignment)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetFontFallback", pure(formats) set_font_fallback)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontFallback", pure(memory) get_font_fallback)),
        Slot::Missing("IDWriteTextLayout3::InvalidateLayout"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::SetLineSpacing", pure(memory) set_line_spacing_2)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat2::GetLineSpacing", pure(memory) get_line_spacing_2)),
        Slot::Api(api!(Dwrite, "IDWriteTextLayout3::GetLineMetrics", step(measurer) GetLineMetrics1)),
        Slot::Missing("IDWriteTextLayout4::SetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetFontAxisValueCount", pure(formats) get_font_axis_value_count)),
        Slot::Missing("IDWriteTextLayout4::GetFontAxisValues"),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::GetAutomaticFontAxes", pure(formats) get_automatic_font_axes)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::SetAutomaticFontAxes", pure(formats) set_automatic_font_axes)),
    ],
};

/// IDWriteTextLayout の IUnknown。
pub static IDWRITETEXTLAYOUT_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextLayoutUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteTextFormat::Release", step(owners) Release)),
    ],
};
