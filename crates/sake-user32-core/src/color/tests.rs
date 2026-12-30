//! システムの色の番号の試験。

use proptest::prelude::*;
use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::{Color, SYSTEM_COLORS, get_sys_color};

/// 番号は winuser.h の COLOR_* で、色ごとに違う。
#[test]
fn every_color_has_its_own_number() {
    use Color::{ButtonText, DarkShadow3d, Face3d, GrayText, Highlight, HighlightText, Hilight3d, Light3d, Shadow3d, Window, WindowFrame, WindowText};
    let colors = [Window, WindowFrame, WindowText, Highlight, HighlightText, Face3d, Shadow3d, GrayText, ButtonText, Hilight3d, DarkShadow3d, Light3d];
    assert_eq!(colors.map(Color::index), [5, 6, 8, 13, 14, 15, 16, 17, 18, 20, 21, 22]);
}

proptest! {
    #[test]
    fn only_table_numbers_have_colors(index in prop_oneof![0_u32..64, any::<u32>()]) {
        let expected = match SYSTEM_COLORS.get(sake_num::host_len(index)) {
            Some(&color) => Answer::new(color),
            None => Answer::fail(WinError::INVALID_PARAMETER, 0),
        };
        prop_assert_eq!(get_sys_color((), (Index(index),)), Ok(expected));
    }
}
