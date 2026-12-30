//! 文字を重ねる規則の、全ての値についての性質。

use super::Pigment;

/// 薄めた色は不透明度を超えず、薄めなければ筆の不透明度のまま。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_printed_inks() {
    let pigment = Pigment { color: kani::any(), alpha: kani::any(), inks: &[0; 17], linear: &[0; 256], curved: &[0; 256] };
    let ink: u8 = kani::any();
    let [blue, green, red, alpha] = pigment.thinned(ink).to_le_bytes();
    assert!(blue <= alpha && green <= alpha && red <= alpha && alpha <= ink);
    assert!(ink != u8::MAX || alpha == pigment.alpha);
}
