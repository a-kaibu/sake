//! 画面の設定の番号の証明。Windows 実機との照合は guest/screen.c の縦断試験。

use super::{BITS, CURRENT_FIELDS, ENUM_CURRENT_SETTINGS, ENUM_REGISTRY_SETTINGS, settings};

/// 答えるのは 0 から 38 と、今の設定 (今の画面) とレジストリの設定 (始めの画面) だけ。番号の順はビット数ごとに 13 の大きさ。
#[kani::proof]
#[kani::unwind(4)]
fn user_display_settings() {
    let index: u32 = kani::any();
    let any = || if kani::any() { crate::run::Screen::Xga } else { crate::run::Screen::Hd };
    let screens = [any(), any()];
    let found = settings(index, screens);
    assert_eq!(found.is_some(), index < 39 || index >= u32::MAX - 1);
    for (setting, screen) in [(ENUM_CURRENT_SETTINGS, screens[0]), (ENUM_REGISTRY_SETTINGS, screens[1])] {
        let (width, height) = screen.size();
        assert_eq!(settings(setting, screens), Some((CURRENT_FIELDS, BITS, (width as u32, height as u32))));
    }
    if let Some((_, bits, _)) = found.filter(|_| index < 39) {
        assert_eq!(bits, [32, 16, 8][(index / 13) as usize]);
    }
}
