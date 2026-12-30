//! フォントのファイル、ローダー、地域の文字列、代わりのフォントの仮想関数の表。

use super::super::api::owners;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use super::super::file::files;
use super::super::face::glyphs;
use super::super::family::givers;
use sake_dwrite_core::file::analyze::Analyze;
use sake_dwrite_core::giving::Give;
use sake_dwrite_core::giving::calls::LoaderOfFile;
use sake_dwrite_core::file::calls::{get_file_path_from_key, get_file_path_length_from_key, get_last_write_time_from_key, get_reference_key};
use super::super::mapchars::mapper;
use sake_dwrite_core::mapping::MapCharacters;
use super::super::strings::strings;
use sake_dwrite_core::strings::{find_locale_name, get_count, get_locale_name, get_locale_name_length, get_string, get_string_length};
use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};

/// IDWriteFontFile。
pub static IDWRITEFONTFILE: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFile",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFile::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetReferenceKey", pure(files) get_reference_key)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::GetLoader", step(givers) Give<LoaderOfFile>)),
        Slot::Api(api!(Dwrite, "IDWriteFontFile::Analyze", step(glyphs) Analyze)),
    ],
};

/// IDWriteLocalFontFileLoader。
pub static IDWRITELOCALFONTFILELOADER: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoader",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", step(owners) Release)),
        Slot::Missing("IDWriteFontFileLoader::CreateStreamFromKey"),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathLengthFromKey", pure(files) get_file_path_length_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetFilePathFromKey", pure(files) get_file_path_from_key)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey", pure(files) get_last_write_time_from_key)),
    ],
};

/// IDWriteLocalizedStrings。
pub static IDWRITELOCALIZEDSTRINGS: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStrings",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetCount", pure(strings) get_count)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::FindLocaleName", pure(strings) find_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleNameLength", pure(strings) get_locale_name_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetLocaleName", pure(strings) get_locale_name)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetStringLength", pure(strings) get_string_length)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::GetString", pure(strings) get_string)),
    ],
};

/// IDWriteFontFamily の IUnknown。
pub static IDWRITEFONTFAMILY_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFamilyUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFamily::Release", step(owners) Release)),
    ],
};

/// IDWriteLocalizedStrings の IUnknown。
pub static IDWRITELOCALIZEDSTRINGS_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalizedStringsUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteLocalizedStrings::Release", step(owners) Release)),
    ],
};

/// IDWriteLocalFontFileLoader の IUnknown。
pub static IDWRITELOCALFONTFILELOADER_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteLocalFontFileLoaderUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteLocalFontFileLoader::Release", step(owners) Release)),
    ],
};

/// IDWriteFontFallback と IDWriteFontFallback1。
pub static IDWRITEFONTFALLBACK1: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallback1",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::MapCharacters", step(mapper) MapCharacters)),
        Slot::Missing("IDWriteFontFallback1::MapCharacters"),
    ],
};

/// IDWriteFontFallback の IUnknown。
pub static IDWRITEFONTFALLBACK_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteFontFallbackUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteFontFallback::Release", step(owners) Release)),
    ],
};
