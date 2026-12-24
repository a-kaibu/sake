//! 書体の集まりのオブジェクト (集まり・家族・一覧・書体・実体・ファイル・文字列) の仮想関数の表。並びは dwrite.h から dwrite_3.h の宣言の順。
//!
//! 版の違うインターフェイスは同じポインタで答える (Windows 実機 guest/dwobj.golden の query) ので、表は最も新しい版の一つだけを置く。

use super::api::{add_ref, query_interface, release};
use super::collection::{find_family_name, get_font_family, get_font_family_count, get_font_family_model, get_font_from_font_face};
use super::face::{get_design_glyph_metrics, get_face_metrics, get_face_simulations, get_gdi_compatible_metrics, get_glyph_count, get_glyph_indices, get_index, get_recommended_rendering_mode, get_type, is_symbol_face, release_font_table, try_get_font_table};
use super::family::{get_family_names, get_first_matching_font, get_font, get_font_collection, get_font_count, get_matching_fonts};
use super::file::{analyze, get_file_path_from_key, get_file_path_length_from_key, get_files, get_last_write_time_from_key, get_loader, get_reference_key};
use super::font::{create_font_face, get_face_names, get_font_family_of, get_informational_strings, get_metrics, get_simulations, get_stretch, get_style, get_weight, has_character, is_symbol_font};
use super::outline::get_glyph_run_outline;
use super::mapchars::map_characters;
use super::strings::{find_locale_name, get_count, get_locale_name, get_locale_name_length, get_string, get_string_length};
use crate::win::api::{Api, Dll, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDWriteFontCollection から IDWriteFontCollection3。
pub static IDWRITEFONTCOLLECTION3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontCollection3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamilyCount", typed get_font_family_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamily", typed get_font_family)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::FindFamilyName", typed find_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFromFontFace", typed get_font_from_font_face)),
        Slot::Missing("IDWriteFontCollection1::GetFontSet"),
        Slot::Missing("IDWriteFontCollection1::GetFontFamily"),
        Slot::Missing("IDWriteFontCollection2::GetFontFamily"),
        Slot::Missing("IDWriteFontCollection2::GetMatchingFonts"),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection2::GetFontFamilyModel", typed get_font_family_model)),
        Slot::Missing("IDWriteFontCollection2::GetFontSet"),
        Slot::Missing("IDWriteFontCollection3::GetExpirationEvent"),
    ],
};

/// IDWriteFontFamily から IDWriteFontFamily2。
pub static IDWRITEFONTFAMILY2: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamily2",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCollection", typed get_font_collection)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCount", typed get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFont", typed get_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFamilyNames", typed get_family_names)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFirstMatchingFont", typed get_first_matching_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetMatchingFonts", typed get_matching_fonts)),
        Slot::Missing("IDWriteFontFamily1::GetFontLocality"),
        Slot::Missing("IDWriteFontFamily1::GetFont"),
        Slot::Missing("IDWriteFontFamily1::GetFontFaceReference"),
        Slot::Missing("IDWriteFontFamily2::GetMatchingFonts"),
        Slot::Missing("IDWriteFontFamily2::GetFontSet"),
    ],
};

/// IDWriteFontList から IDWriteFontList2。
pub static IDWRITEFONTLIST2: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontList2",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontList::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCollection", typed get_font_collection)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCount", typed get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFont", typed get_font)),
        Slot::Missing("IDWriteFontList1::GetFontLocality"),
        Slot::Missing("IDWriteFontList1::GetFont"),
        Slot::Missing("IDWriteFontList1::GetFontFaceReference"),
        Slot::Missing("IDWriteFontList2::GetFontSet"),
    ],
};

/// IDWriteFont から IDWriteFont3。
pub static IDWRITEFONT3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFont3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFont::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFont::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFont::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFontFamily", typed get_font_family_of)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetWeight", typed get_weight)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStretch", typed get_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStyle", typed get_style)),
        Slot::Api(api!(Dwrite, "IDWriteFont::IsSymbolFont", typed is_symbol_font)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFaceNames", typed get_face_names)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetInformationalStrings", typed get_informational_strings)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetSimulations", typed get_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetMetrics", typed get_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFont::HasCharacter", typed has_character)),
        Slot::Api(api!(Dwrite, "IDWriteFont::CreateFontFace", typed create_font_face)),
        Slot::Missing("IDWriteFont1::GetMetrics"),
        Slot::Missing("IDWriteFont1::GetPanose"),
        Slot::Missing("IDWriteFont1::GetUnicodeRanges"),
        Slot::Missing("IDWriteFont1::IsMonospacedFont"),
        Slot::Missing("IDWriteFont2::IsColorFont"),
        Slot::Missing("IDWriteFont3::CreateFontFace"),
        Slot::Missing("IDWriteFont3::Equals"),
        Slot::Missing("IDWriteFont3::GetFontFaceReference"),
        Slot::Missing("IDWriteFont3::HasCharacter"),
        Slot::Missing("IDWriteFont3::GetLocality"),
    ],
};

/// IDWriteFontFace から IDWriteFontFace7。
pub static IDWRITEFONTFACE7: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFace7",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFace::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetType", typed get_type)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetFiles", typed get_files)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetIndex", typed get_index)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetSimulations", typed get_face_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::IsSymbolFont", typed is_symbol_face)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetMetrics", typed get_face_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphCount", typed get_glyph_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetDesignGlyphMetrics", typed get_design_glyph_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphIndices", typed get_glyph_indices)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::TryGetFontTable", typed try_get_font_table)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::ReleaseFontTable", typed release_font_table)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphRunOutline", typed get_glyph_run_outline)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetRecommendedRenderingMode", typed get_recommended_rendering_mode)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGdiCompatibleMetrics", typed get_gdi_compatible_metrics)),
        Slot::Missing("IDWriteFontFace::GetGdiCompatibleGlyphMetrics"),
        Slot::Missing("IDWriteFontFace1::GetMetrics"),
        Slot::Missing("IDWriteFontFace1::GetGdiCompatibleMetrics"),
        Slot::Missing("IDWriteFontFace1::GetCaretMetrics"),
        Slot::Missing("IDWriteFontFace1::GetUnicodeRanges"),
        Slot::Missing("IDWriteFontFace1::IsMonospacedFont"),
        Slot::Missing("IDWriteFontFace1::GetDesignGlyphAdvances"),
        Slot::Missing("IDWriteFontFace1::GetGdiCompatibleGlyphAdvances"),
        Slot::Missing("IDWriteFontFace1::GetKerningPairAdjustments"),
        Slot::Missing("IDWriteFontFace1::HasKerningPairs"),
        Slot::Missing("IDWriteFontFace1::GetRecommendedRenderingMode"),
        Slot::Missing("IDWriteFontFace1::GetVerticalGlyphVariants"),
        Slot::Missing("IDWriteFontFace1::HasVerticalGlyphVariants"),
        Slot::Missing("IDWriteFontFace2::IsColorFont"),
        Slot::Missing("IDWriteFontFace2::GetColorPaletteCount"),
        Slot::Missing("IDWriteFontFace2::GetPaletteEntryCount"),
        Slot::Missing("IDWriteFontFace2::GetPaletteEntries"),
        Slot::Missing("IDWriteFontFace2::GetRecommendedRenderingMode"),
        Slot::Missing("IDWriteFontFace3::GetFontFaceReference"),
        Slot::Missing("IDWriteFontFace3::GetPanose"),
        Slot::Missing("IDWriteFontFace3::GetWeight"),
        Slot::Missing("IDWriteFontFace3::GetStretch"),
        Slot::Missing("IDWriteFontFace3::GetStyle"),
        Slot::Missing("IDWriteFontFace3::GetFamilyNames"),
        Slot::Missing("IDWriteFontFace3::GetFaceNames"),
        Slot::Missing("IDWriteFontFace3::GetInformationalStrings"),
        Slot::Missing("IDWriteFontFace3::HasCharacter"),
        Slot::Missing("IDWriteFontFace3::GetRecommendedRenderingMode"),
        Slot::Missing("IDWriteFontFace3::IsCharacterLocal"),
        Slot::Missing("IDWriteFontFace3::IsGlyphLocal"),
        Slot::Missing("IDWriteFontFace3::AreCharactersLocal"),
        Slot::Missing("IDWriteFontFace3::AreGlyphsLocal"),
        Slot::Missing("IDWriteFontFace4::GetGlyphImageFormats"),
        Slot::Missing("IDWriteFontFace4::GetGlyphImageFormats2"),
        Slot::Missing("IDWriteFontFace4::GetGlyphImageData"),
        Slot::Missing("IDWriteFontFace4::ReleaseGlyphImageData"),
        Slot::Missing("IDWriteFontFace5::GetFontAxisValueCount"),
        Slot::Missing("IDWriteFontFace5::GetFontAxisValues"),
        Slot::Missing("IDWriteFontFace5::HasVariations"),
        Slot::Missing("IDWriteFontFace5::GetFontResource"),
        Slot::Missing("IDWriteFontFace5::Equals"),
        Slot::Missing("IDWriteFontFace6::GetFamilyNames"),
        Slot::Missing("IDWriteFontFace6::GetFaceNames"),
        Slot::Missing("IDWriteFontFace7::GetPaintFeatureLevel"),
        Slot::Missing("IDWriteFontFace7::CreatePaintReader"),
    ],
};

/// IDWriteFontFace の IDWriteFontFaceReference の面。
pub static IDWRITEFONTFACEREFERENCE: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFaceReference",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::Release", typed release)),
        Slot::Missing("IDWriteFontFaceReference::CreateFontFace"),
        Slot::Missing("IDWriteFontFaceReference::CreateFontFaceWithSimulations"),
        Slot::Missing("IDWriteFontFaceReference::Equals"),
        Slot::Missing("IDWriteFontFaceReference::GetFontFaceIndex"),
        Slot::Missing("IDWriteFontFaceReference::GetSimulations"),
        Slot::Missing("IDWriteFontFaceReference::GetFontFile"),
        Slot::Missing("IDWriteFontFaceReference::GetLocalFileSize"),
        Slot::Missing("IDWriteFontFaceReference::GetFileSize"),
        Slot::Missing("IDWriteFontFaceReference::GetFileTime"),
        Slot::Missing("IDWriteFontFaceReference::GetLocality"),
        Slot::Missing("IDWriteFontFaceReference::EnqueueFontDownloadRequest"),
        Slot::Missing("IDWriteFontFaceReference::EnqueueCharacterDownloadRequest"),
        Slot::Missing("IDWriteFontFaceReference::EnqueueGlyphDownloadRequest"),
        Slot::Missing("IDWriteFontFaceReference::EnqueueFileFragmentDownloadRequest"),
    ],
};

/// IDWriteFontFile。
pub static IDWRITEFONTFILE: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFile",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFile::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetReferenceKey", typed get_reference_key)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetLoader", typed get_loader)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Analyze", typed analyze)),
    ],
};

/// IDWriteLocalFontFileLoader。
pub static IDWRITELOCALFONTFILELOADER: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoader",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", typed release)),
        Slot::Missing("IDWriteFontFileLoader::CreateStreamFromKey"),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathLengthFromKey", typed get_file_path_length_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathFromKey", typed get_file_path_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey", typed get_last_write_time_from_key)),
    ],
};

/// IDWriteLocalizedStrings。
pub static IDWRITELOCALIZEDSTRINGS: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStrings",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetCount", typed get_count)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::FindLocaleName", typed find_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleNameLength", typed get_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleName", typed get_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetStringLength", typed get_string_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetString", typed get_string)),
    ],
};

/// IDWriteFontFamily の IUnknown。
pub static IDWRITEFONTFAMILY_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamilyUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", typed release)),
    ],
};

/// IDWriteLocalizedStrings の IUnknown。
pub static IDWRITELOCALIZEDSTRINGS_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStringsUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", typed release)),
    ],
};

/// IDWriteLocalFontFileLoader の IUnknown。
pub static IDWRITELOCALFONTFILELOADER_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoaderUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", typed release)),
    ],
};

/// IDWriteFontFallback と IDWriteFontFallback1。
pub static IDWRITEFONTFALLBACK1: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallback1",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", typed release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::MapCharacters", typed map_characters)),
        Slot::Missing("IDWriteFontFallback1::MapCharacters"),
    ],
};

/// IDWriteFontFallback の IUnknown。
pub static IDWRITEFONTFALLBACK_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallbackUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", typed add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", typed release)),
    ],
};
