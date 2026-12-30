//! テーマの有無と暗い色の関数の表。処理は `sake_uxtheme_core::themes`。

use sake::win::api::{Api, api};
use sake_uxtheme_core::themes::{
    flush_menu_themes, get_is_immersive_color_using_high_contrast, get_theme_app_properties, is_app_themed, is_theme_active,
    refresh_immersive_color_policy_state, set_preferred_app_mode, should_apps_use_dark_mode,
};

use crate::uxtheme::needs::{stateless, themes};

/// テーマの有無と暗い色の関数 (ダークモードの序数の名前は sake の `ORDINALS`)。
pub static APIS: [Api; 8] = [
    api!(Uxtheme, "IsAppThemed", narrow pure(themes) is_app_themed),
    api!(Uxtheme, "IsThemeActive", narrow pure(themes) is_theme_active),
    api!(Uxtheme, "GetThemeAppProperties", narrow pure(themes) get_theme_app_properties),
    api!(Uxtheme, "RefreshImmersiveColorPolicyState", pure(themes) refresh_immersive_color_policy_state),
    api!(Uxtheme, "GetIsImmersiveColorUsingHighContrast", narrow pure(themes) get_is_immersive_color_using_high_contrast),
    api!(Uxtheme, "ShouldAppsUseDarkMode", pure(themes) should_apps_use_dark_mode),
    api!(Uxtheme, "SetPreferredAppMode", pure(themes) set_preferred_app_mode),
    api!(Uxtheme, "FlushMenuThemes", pure(stateless) flush_menu_themes),
];
