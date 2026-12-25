//! 最も近い色の選び方の、全ての値についての性質。

use super::{Palette, distance};
use crate::win::gdiplus::image::format::PixelFormat;

/// 三色のパレットのどれより遠くなく、同じ遠さなら前の番号を選ぶ。1 ビットの番号には多すぎて選べない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_nearest_color() {
    let colors: [u32; 3] = kani::any();
    let color: [u8; 4] = kani::any();
    let Some(chosen) = Palette { flags: 0, colors: colors.to_vec() }.nearest(PixelFormat::Index8, color).map(usize::from) else { panic!("8 ビットの番号は選べる") };
    let cut = color.map(|value| (value >> 4) * 17);
    let own = |entry: u32| i64::from(entry >> 24) - 255;
    let away = colors.map(|entry| distance(cut, entry.to_le_bytes()));
    assert!(Palette { flags: 0, colors: colors.to_vec() }.nearest(PixelFormat::Index1, color).is_none());
    assert!(chosen < 3 && i64::from(away[0]) >= own(colors[0]) * own(colors[0]));
    for index in 0..3 {
        assert!(away[chosen] <= away[index] && (away[chosen] < away[index] || chosen <= index));
    }
}
