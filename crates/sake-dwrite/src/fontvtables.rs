//! 書体の集まりのオブジェクト (集まり・家族・一覧・書体・実体・ファイル・文字列) の仮想関数の表。並びは dwrite.h から dwrite_3.h の宣言の順。
//!
//! 版の違うインターフェイスは同じポインタで答える (Windows 実機 guest/dwobj.golden の query) ので、表は最も新しい版の一つだけを置く。

use super::api::owners;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use super::collection::{collections, faces};
use super::face::glyphs;
use sake_dwrite_core::faces::calls::{GetDesignGlyphMetrics, TryGetFontTable, get_gdi_compatible_metrics, get_glyph_indices, get_recommended_rendering_mode};
use sake_dwrite_core::faces::{get_glyph_count, get_index, get_type, release_font_table};
use super::family::givers;
use sake_dwrite_core::giving::Give;
use sake_dwrite_core::giving::faces::{FamilyNamesOfFace, NamesOfFace};
use sake_dwrite_core::giving::calls::{AllMatches, CollectionOfList, FamilyOfCollection, FamilyOfFont, FirstMatch, FaceOfFont, FilesOfFace, FontOfFace, FontOfList, NamesOfFamily, NamesOfFont, get_font_count};
use sake_dwrite_core::fonts::calls::{GetInformationalStrings, has_character};
use sake_dwrite_core::collections::{find_family_name, get_font_family_count, get_font_family_model, get_metrics, get_simulations, get_stretch, get_style, get_weight, is_symbol_font};
use sake_dwrite_core::outline::calls::GetGlyphRunOutline;
use sake_dwrite_core::newer::glyphs::{get_design_glyph_advances, get_kerning_pair_adjustments, has_kerning_pairs};
use sake_dwrite_core::newer::calls::{get_metrics1, get_panose, has_character_now, is_monospaced};
use sake_dwrite_core::newer::compatible::{get_gdi_compatible_glyph_advances, get_gdi_compatible_metrics1};
use sake_dwrite_core::newer::coverage::{are_characters_local, are_glyphs_local, get_caret_metrics, get_color_palette_count, get_locality, get_palette_entry_count, get_unicode_ranges, has_vertical_glyph_variants, is_color_font, is_glyph_local};
use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};

mod files;
pub use files::{IDWRITEFONTFILE, IDWRITELOCALFONTFILELOADER, IDWRITELOCALIZEDSTRINGS, IDWRITEFONTFAMILY_UNKNOWN, IDWRITELOCALIZEDSTRINGS_UNKNOWN, IDWRITELOCALFONTFILELOADER_UNKNOWN, IDWRITEFONTFALLBACK1, IDWRITEFONTFALLBACK_UNKNOWN};

/// IDWriteFontCollection から IDWriteFontCollection3。
pub static IDWRITEFONTCOLLECTION3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontCollection3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamilyCount", pure(collections) get_font_family_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFamily", step(givers) Give<FamilyOfCollection>)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::FindFamilyName", pure(collections) find_family_name)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection::GetFontFromFontFace", step(givers) Give<FontOfFace>)),
        Slot::Missing("IDWriteFontCollection1::GetFontSet"),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection1::GetFontFamily", step(givers) Give<FamilyOfCollection>)),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection2::GetFontFamily", step(givers) Give<FamilyOfCollection>)),
        Slot::Missing("IDWriteFontCollection2::GetMatchingFonts"),
        Slot::Api(api!(Dwrite, "IDWriteFontCollection2::GetFontFamilyModel", pure(collections) get_font_family_model)),
        Slot::Missing("IDWriteFontCollection2::GetFontSet"),
        Slot::Missing("IDWriteFontCollection3::GetExpirationEvent"),
    ],
};

/// IDWriteFontFamily から IDWriteFontFamily2。
pub static IDWRITEFONTFAMILY2: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamily2",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCollection", step(givers) Give<CollectionOfList>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFontCount", pure(givers) get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFont", step(givers) Give<FontOfList>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFamilyNames", step(givers) Give<NamesOfFamily>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetFirstMatchingFont", step(givers) Give<FirstMatch>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::GetMatchingFonts", step(givers) Give<AllMatches>)),
        Slot::Missing("IDWriteFontFamily1::GetFontLocality"),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily1::GetFont", step(givers) Give<FontOfList>)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontList::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCollection", step(givers) Give<CollectionOfList>)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFontCount", pure(givers) get_font_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontList::GetFont", step(givers) Give<FontOfList>)),
        Slot::Missing("IDWriteFontList1::GetFontLocality"),
        Slot::Api(api!(Dwrite, "IDWriteFontList1::GetFont", step(givers) Give<FontOfList>)),
        Slot::Missing("IDWriteFontList1::GetFontFaceReference"),
        Slot::Missing("IDWriteFontList2::GetFontSet"),
    ],
};

/// IDWriteFont から IDWriteFont3。
pub static IDWRITEFONT3: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFont3",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFont::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFont::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFont::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFontFamily", step(givers) Give<FamilyOfFont>)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetWeight", pure(collections) get_weight)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStretch", pure(collections) get_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetStyle", pure(collections) get_style)),
        Slot::Api(api!(Dwrite, "IDWriteFont::IsSymbolFont", pure(collections) is_symbol_font)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetFaceNames", step(givers) Give<NamesOfFont>)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetInformationalStrings", step(glyphs) GetInformationalStrings)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetSimulations", pure(collections) get_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFont::GetMetrics", pure(collections) get_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFont::HasCharacter", pure(glyphs) has_character)),
        Slot::Api(api!(Dwrite, "IDWriteFont::CreateFontFace", step(givers) Give<FaceOfFont>)),
        Slot::Api(api!(Dwrite, "IDWriteFont1::GetMetrics", pure(glyphs) get_metrics1)),
        Slot::Api(api!(Dwrite, "IDWriteFont1::GetPanose", pure(glyphs) get_panose)),
        Slot::Api(api!(Dwrite, "IDWriteFont1::GetUnicodeRanges", pure(glyphs) get_unicode_ranges)),
        Slot::Api(api!(Dwrite, "IDWriteFont1::IsMonospacedFont", pure(glyphs) is_monospaced)),
        Slot::Api(api!(Dwrite, "IDWriteFont2::IsColorFont", pure(glyphs) is_color_font)),
        Slot::Api(api!(Dwrite, "IDWriteFont3::CreateFontFace", step(givers) Give<FaceOfFont>)),
        Slot::Missing("IDWriteFont3::Equals"),
        Slot::Missing("IDWriteFont3::GetFontFaceReference"),
        Slot::Api(api!(Dwrite, "IDWriteFont3::HasCharacter", pure(glyphs) has_character_now)),
        Slot::Api(api!(Dwrite, "IDWriteFont3::GetLocality", pure(glyphs) get_locality)),
    ],
};

/// IDWriteFontFace から IDWriteFontFace7。
pub static IDWRITEFONTFACE7: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFace7",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFace::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetType", pure(faces) get_type)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetFiles", step(givers) Give<FilesOfFace>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetIndex", pure(faces) get_index)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetSimulations", pure(faces) get_simulations)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::IsSymbolFont", pure(faces) is_symbol_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetMetrics", pure(faces) get_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphCount", pure(faces) get_glyph_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetDesignGlyphMetrics", step(glyphs) GetDesignGlyphMetrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphIndices", pure(glyphs) get_glyph_indices)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::TryGetFontTable", step(glyphs) TryGetFontTable)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::ReleaseFontTable", pure(faces) release_font_table)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGlyphRunOutline", step(glyphs) GetGlyphRunOutline)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetRecommendedRenderingMode", pure(glyphs) get_recommended_rendering_mode)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace::GetGdiCompatibleMetrics", pure(glyphs) get_gdi_compatible_metrics)),
        Slot::Missing("IDWriteFontFace::GetGdiCompatibleGlyphMetrics"),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetMetrics", pure(glyphs) get_metrics1)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetGdiCompatibleMetrics", pure(glyphs) get_gdi_compatible_metrics1)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetCaretMetrics", pure(glyphs) get_caret_metrics)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetUnicodeRanges", pure(glyphs) get_unicode_ranges)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::IsMonospacedFont", pure(glyphs) is_monospaced)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetDesignGlyphAdvances", pure(glyphs) get_design_glyph_advances)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetGdiCompatibleGlyphAdvances", pure(glyphs) get_gdi_compatible_glyph_advances)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::GetKerningPairAdjustments", pure(glyphs) get_kerning_pair_adjustments)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::HasKerningPairs", pure(glyphs) has_kerning_pairs)),
        Slot::Missing("IDWriteFontFace1::GetRecommendedRenderingMode"),
        Slot::Missing("IDWriteFontFace1::GetVerticalGlyphVariants"),
        Slot::Api(api!(Dwrite, "IDWriteFontFace1::HasVerticalGlyphVariants", pure(glyphs) has_vertical_glyph_variants)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace2::IsColorFont", pure(glyphs) is_color_font)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace2::GetColorPaletteCount", pure(glyphs) get_color_palette_count)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace2::GetPaletteEntryCount", pure(glyphs) get_palette_entry_count)),
        Slot::Missing("IDWriteFontFace2::GetPaletteEntries"),
        Slot::Missing("IDWriteFontFace2::GetRecommendedRenderingMode"),
        Slot::Missing("IDWriteFontFace3::GetFontFaceReference"),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetPanose", pure(glyphs) get_panose)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetWeight", pure(faces) get_weight)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetStretch", pure(faces) get_stretch)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetStyle", pure(faces) get_style)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetFamilyNames", step(givers) Give<FamilyNamesOfFace>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetFaceNames", step(givers) Give<NamesOfFace>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::GetInformationalStrings", step(glyphs) GetInformationalStrings)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::HasCharacter", pure(glyphs) has_character_now)),
        Slot::Missing("IDWriteFontFace3::GetRecommendedRenderingMode"),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::IsCharacterLocal", pure(glyphs) has_character_now)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::IsGlyphLocal", pure(glyphs) is_glyph_local)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::AreCharactersLocal", pure(glyphs) are_characters_local)),
        Slot::Api(api!(Dwrite, "IDWriteFontFace3::AreGlyphsLocal", pure(glyphs) are_glyphs_local)),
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
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFaceReference::Release", step(owners) Release)),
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
