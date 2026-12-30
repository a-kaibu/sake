//! Windows の export に名前の無い序数の、互換層での名前。

use super::Dll;

/// Windows の export に名前の無い序数の関数 (モジュール、序数、互換層での名前)。名前のある序数は、測った表
/// ([`crate::win::exports::by_ordinal`]、guest/ordinals.golden) の名前で引くので、ここに書かない。
pub static ORDINALS: &[(Dll, u16, &str)] = &[
    (Dll::Comctl32, 381, "LoadIconWithScaleDown"), // 版 6 の序数 (測った 5.82 に無い)
    (Dll::Comctl32, 411, "GetWindowSubclass"),
    (Dll::Shlwapi, 198, "SHSearchMapInt"),
    (Dll::Shlwapi, 208, "FDSA_Initialize"),
    (Dll::Shlwapi, 209, "FDSA_Destroy"),
    (Dll::Shlwapi, 210, "FDSA_InsertItem"),
    (Dll::Shlwapi, 211, "FDSA_DeleteItem"),
    (Dll::Uxtheme, 104, "RefreshImmersiveColorPolicyState"),
    (Dll::Uxtheme, 106, "GetIsImmersiveColorUsingHighContrast"),
    (Dll::Uxtheme, 132, "ShouldAppsUseDarkMode"),
    (Dll::Uxtheme, 135, "SetPreferredAppMode"),
    (Dll::Uxtheme, 136, "FlushMenuThemes"),
    (Dll::Xinput1_3, 100, "XInputGetStateEx"),
    (Dll::Xinput1_4, 100, "XInputGetStateEx"),
];

/// DLL `stem` の名前の無い序数 `ordinal` の、互換層での名前 ([`ORDINALS`])。表に無ければ `#番号`。
///
/// # 契約
/// - 後: 表に在ればその名前、無ければ `#番号` @test(sake::guests x64proc::the_default_host_matches_windows)
#[must_use]
pub fn nameless_or_number(stem: &str, ordinal: u16) -> String {
    for (dll, number, name) in ORDINALS {
        if Dll::named(stem) == Some(*dll) && *number == ordinal {
            return (*name).to_owned();
        }
    }
    format!("#{ordinal}")
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 測った DLL の名前のある序数と無い序数は、手で書く表に置かない (版 6 の comctl32 の 381 は、測った 5.82 に無い)。
    #[test]
    fn hand_written_ordinals_are_not_measured_ones() {
        for &(module, ordinal, _) in ORDINALS {
            use crate::win::exports::{Exported::Nameless, by_ordinal};
            assert!((module, ordinal) == (Dll::Comctl32, 381) || matches!(by_ordinal(module.name(), ordinal), None | Some(Nameless)), "{module:?} #{ordinal}");
        }
    }
}
