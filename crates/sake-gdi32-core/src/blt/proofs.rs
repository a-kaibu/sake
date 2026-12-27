//! 白黒と色の間の画素の Kani ハーネス。

use super::Mix;

/// 任意の値と色で、白黒から色は白だけが背景の色で他は文字の色、色から白黒は背景と等しい値だけが白。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_mixed_pixel() {
    let (raw, text, back): (u32, u32, u32) = kani::any();
    assert_eq!(Mix::Same.apply(raw), raw);
    let painted = Mix::Painted { text, back }.apply(raw);
    assert_eq!(painted, if raw == 0x00FF_FFFF { back } else { text });
    let matched = Mix::Matched(back).apply(raw);
    assert_eq!(matched == 0x00FF_FFFF, raw == back);
    assert!(matched == 0 || matched == 0x00FF_FFFF);
}
