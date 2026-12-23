//! 文字を重ねる規則の、全ての値についての性質。

use super::{Pigment, within};

/// 描く位置は、描く幅・切る範囲・絵の三つの範囲の全てに入り、三つに入る位置は必ず描く。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_printed_spans() {
    let (from, count, limit): (i64, u64, u32) = (kani::any(), kani::any(), kani::any());
    let clip: Option<(i64, i64)> = kani::any();
    kani::assume(count <= u64::from(u32::MAX));
    let span = within(from, count, clip, limit);
    let at: u32 = kani::any();
    let place = i64::from(at);
    let drawn = place >= from && place < from.saturating_add_unsigned(count);
    let kept = clip.is_none_or(|(first, last)| (first..last).contains(&place));
    assert!(span.contains(&at) == (drawn && kept && at < limit));
}

/// 薄めた色は不透明度を超えず、薄めなければ筆の不透明度のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_printed_inks() {
    let pigment = Pigment { color: kani::any(), alpha: kani::any(), inks: &[0; 17], linear: &[0; 256], curved: &[0; 256] };
    let ink: u8 = kani::any();
    let [blue, green, red, alpha] = pigment.thinned(ink).to_le_bytes();
    assert!(blue <= alpha && green <= alpha && red <= alpha && alpha <= ink);
    assert!(ink != u8::MAX || alpha == pigment.alpha);
}
