//! システムの色の番号の試験。

use super::Color;

/// 番号は winuser.h の COLOR_* で、色ごとに違う。
#[test]
fn every_color_has_its_own_number() {
    use Color::{ButtonText, DarkShadow3d, Face3d, GrayText, Highlight, HighlightText, Hilight3d, Light3d, Shadow3d, Window, WindowFrame, WindowText};
    let colors = [Window, WindowFrame, WindowText, Highlight, HighlightText, Face3d, Shadow3d, GrayText, ButtonText, Hilight3d, DarkShadow3d, Light3d];
    assert_eq!(colors.map(Color::index), [5, 6, 8, 13, 14, 15, 16, 17, 18, 20, 21, 22]);
}
