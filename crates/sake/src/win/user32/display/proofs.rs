//! 画面の設定の番号の証明。Windows 実機との照合は guest/screen.c の縦断試験。

use super::settings;

/// 答えるのは 0 から 38 と、今の設定とレジストリの設定 (同じ値) だけ。番号の順はビット数ごとに 13 の大きさ。
#[kani::proof]
#[kani::unwind(4)]
fn user_display_settings() {
    let index: u32 = kani::any();
    let found = settings(index);
    assert_eq!(found.is_some(), index < 39 || index >= u32::MAX - 1);
    assert!(settings(u32::MAX) == settings(u32::MAX - 1));
    if let Some((_, bits, _)) = found.filter(|_| index < 39) {
        assert_eq!(bits, [32, 16, 8][(index / 13) as usize]);
    }
}
