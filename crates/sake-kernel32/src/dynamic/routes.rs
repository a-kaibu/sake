//! `LoadLibraryExW` で測った名前の道 (guest/loadexw.golden・guest/apisetcom.golden・guest/winrtinit.golden)。

use sake::win::error::WinError;

/// LOAD_LIBRARY_SEARCH_SYSTEM32
pub(super) const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

/// 行き先の DLL が Windows で初めて読み込まれたときの最後のエラー。読み込んであった DLL の名前を読んでも最後のエラーは変わらない
/// (guest/loadexw.golden の user32 の旗 0、guest/winrtinit.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum First {
    /// 変えない。
    Keep,
    /// この値にする。
    Set(WinError),
}

/// DLL `target` (".dll" を外した小文字) が初めて読み込まれたときの最後のエラー。
///
/// # 契約
/// - 後: combase と dwmapi は ERROR_FILE_NOT_FOUND、user32 は ERROR_SXS_KEY_NOT_FOUND、uxtheme・d2d1・d3d11・wintrust は 0、comctl32 は ERROR_MOD_NOT_FOUND、dwrite は ERROR_INSUFFICIENT_BUFFER、他は変えない @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests apisetcom::the_default_host_matches_windows) @kani(load_ex_routes)
pub(super) const fn first_load(target: &str) -> First {
    match target.as_bytes() {
        b"combase" | b"dwmapi" => First::Set(WinError::FILE_NOT_FOUND),
        b"comctl32" => First::Set(WinError::MOD_NOT_FOUND),
        b"user32" => First::Set(WinError::SXS_KEY_NOT_FOUND),
        b"d2d1" | b"d3d11" | b"uxtheme" | b"wintrust" => First::Set(WinError::SUCCESS),
        b"dwrite" => First::Set(WinError::INSUFFICIENT_BUFFER),
        _ => First::Keep,
    }
}

/// `LoadLibraryExW` の旗 `flags` を測ったか (0 と LOAD_LIBRARY_SEARCH_SYSTEM32。どちらも測った名前の答えは同じ)。
///
/// # 契約
/// - 後: 0 か LOAD_LIBRARY_SEARCH_SYSTEM32 なら真、他は偽 @kani(load_ex_routes)
pub(super) const fn measured_flags(flags: u32) -> bool {
    matches!(flags, 0 | LOAD_LIBRARY_SEARCH_SYSTEM32)
}
