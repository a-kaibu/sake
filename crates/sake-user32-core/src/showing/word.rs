//! WINDOWPOS に書く後ろの窓の語。

use sake_winapi::args::Hwnd;

use super::Behind;
use crate::dialog::end::OTHER_APP_WINDOW;

/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;

impl Behind<Hwnd> {
    /// WINDOWPOS に書く後ろの窓の語。
    ///
    /// # 契約
    /// - 後: 指定なしは 0、ゲストの窓でないものは [`OTHER_APP_WINDOW`]、HWND_BOTTOM は 1、窓はそのハンドル @test(sake::guests wizshow::the_default_host_matches_windows)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Self::Unset => 0,
            Self::Foreign => OTHER_APP_WINDOW,
            Self::Bottom => HWND_BOTTOM,
            Self::Window(window) => window.0,
        }
    }
}
