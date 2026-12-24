//! 字の幅を測る字の作り方と、画素の列の範囲の証明。Windows 実機との照合は guest/textink.c と guest/textkeep.c の縦断試験。

use super::Smooth;

/// 白黒は面にも前の使い方にも依らず、灰色は今の面だけに、ClearType は今の面か前の使い方に依ること。知らない品質だけを断ること。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_smooth_forms() {
    let (quality, deep, kept): (u8, bool, bool) = (kani::any(), kani::any(), kani::any());
    let found = Smooth::of(quality, deep, kept);
    let wanted = match quality {
        3 => Some(Smooth::Bilevel),
        4 if deep => Some(Smooth::Gray),
        4 => Some(Smooth::Bilevel),
        0..=6 if deep || kept => Some(Smooth::Clear),
        0..=6 => Some(Smooth::Bilevel),
        _ => None,
    };
    assert_eq!(found, wanted);
}

/// 32 ビットの任意の輪郭の両端で、左の列は左端以上の標本を持つ最も左の列、右の列は右端以下の標本を持つ最も右の列の次で、断らないこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_glyph_edges() {
    let (least, most): (i32, i32) = (kani::any(), kani::any());
    let (least, most) = (i64::from(least), i64::from(most));
    let (smooth, parts) = match kani::any::<u8>() {
        0 => (Smooth::Bilevel, 1i64),
        1 => (Smooth::Gray, 4),
        _ => (Smooth::Clear, 6),
    };
    let found = smooth.columns(least, most);
    assert!(found.is_some());
    if let Some((left, right)) = found {
        // 標本 k の真ん中 (画素の 1 / (128 parts) を単位に)。
        let center = |k: i64| 128 * k + 64;
        let (from, to) = (least * 2 * parts, most * 2 * parts);
        assert!(center(left * parts - 1) < from && from <= center(left * parts + parts - 1));
        assert!(center((right - 1) * parts) <= to && to < center(right * parts));
    }
}
