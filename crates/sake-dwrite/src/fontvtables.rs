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
use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};

/// IDWriteFontCollection から IDWriteFontCollection3。
pub static IDWRITEFONTCOLLECTION3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontCollection3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamilyCount", get_font_family_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamily", get_font_family)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::FindFamilyName", find_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFromFontFace", get_font_from_font_face)),
        Slot::Missing("IDWriteFontCollection1::GetFontSet"),
        Slot::Missing("IDWriteFontCollection1::GetFontFamily"),
        Slot::Missing("IDWriteFontCollection2::GetFontFamily"),
        Slot::Missing("IDWriteFontCollection2::GetMatchingFonts"),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection2::GetFontFamilyModel", get_font_family_model)),
        Slot::Missing("IDWriteFontCollection2::GetFontSet"),
        Slot::Missing("IDWriteFontCollection3::GetExpirationEvent"),
    ],
};

/// IDWriteFontFamily から IDWriteFontFamily2。
pub static IDWRITEFONTFAMILY2: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamily2",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCollection", get_font_collection)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCount", get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFont", get_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFamilyNames", get_family_names)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFirstMatchingFont", get_first_matching_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetMatchingFonts", get_matching_fonts)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontList::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCollection", get_font_collection)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCount", get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFont", get_font)),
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
        Slot::Api(api!(Dwrite, "IDWriteFont::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFont::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFont::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFontFamily", get_font_family_of)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetWeight", get_weight)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStretch", get_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStyle", get_style)),
        Slot::Api(api!(Dwrite, "IDWriteFont::IsSymbolFont", is_symbol_font)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFaceNames", get_face_names)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetInformationalStrings", get_informational_strings)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetSimulations", get_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetMetrics", get_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFont::HasCharacter", has_character)),
        Slot::Api(api!(Dwrite, "IDWriteFont::CreateFontFace", create_font_face)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontFace::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetType", get_type)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetFiles", get_files)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetIndex", get_index)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetSimulations", get_face_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::IsSymbolFont", is_symbol_face)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetMetrics", get_face_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphCount", get_glyph_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetDesignGlyphMetrics", get_design_glyph_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphIndices", get_glyph_indices)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::TryGetFontTable", try_get_font_table)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::ReleaseFontTable", release_font_table)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphRunOutline", get_glyph_run_outline)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetRecommendedRenderingMode", get_recommended_rendering_mode)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGdiCompatibleMetrics", get_gdi_compatible_metrics)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::Release", portable release)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontFile::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetReferenceKey", get_reference_key)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetLoader", get_loader)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Analyze", analyze)),
    ],
};

/// IDWriteLocalFontFileLoader。
pub static IDWRITELOCALFONTFILELOADER: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoader",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", portable release)),
        Slot::Missing("IDWriteFontFileLoader::CreateStreamFromKey"),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathLengthFromKey", get_file_path_length_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathFromKey", get_file_path_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey", get_last_write_time_from_key)),
    ],
};

/// IDWriteLocalizedStrings。
pub static IDWRITELOCALIZEDSTRINGS: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStrings",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetCount", get_count)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::FindLocaleName", find_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleNameLength", get_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleName", get_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetStringLength", get_string_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetString", get_string)),
    ],
};

/// IDWriteFontFamily の IUnknown。
pub static IDWRITEFONTFAMILY_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamilyUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", portable release)),
    ],
};

/// IDWriteLocalizedStrings の IUnknown。
pub static IDWRITELOCALIZEDSTRINGS_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStringsUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", portable release)),
    ],
};

/// IDWriteLocalFontFileLoader の IUnknown。
pub static IDWRITELOCALFONTFILELOADER_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoaderUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", portable release)),
    ],
};

/// IDWriteFontFallback と IDWriteFontFallback1。
pub static IDWRITEFONTFALLBACK1: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallback1",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", portable release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::MapCharacters", map_characters)),
        Slot::Missing("IDWriteFontFallback1::MapCharacters"),
    ],
};

/// IDWriteFontFallback の IUnknown。
pub static IDWRITEFONTFALLBACK_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallbackUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", portable query_interface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", portable add_ref)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", portable release)),
    ],
};
