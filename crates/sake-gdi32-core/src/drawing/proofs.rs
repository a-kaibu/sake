//! 描く関数の入り口の Kani ハーネス。

use sake_winapi::args::{Extent, Hdc};

use super::transfer::nothing_to_stretch;

/// 伸縮する転送 (StretchBlt・PlgBlt) の始めの答え: 任意の DC と大きさで、NULL の DC は FALSE、0 か負の大きさは TRUE、他は転送する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_nothing_to_stretch() {
    let (dc, width, height): (u32, i32, i32) = kani::any();
    let answer = nothing_to_stretch(Hdc(dc), Extent(width), Extent(height));
    let transferring = dc != 0 && width > 0 && height > 0;
    match answer {
        Some(answer) => assert!(!transferring && answer.value == u32::from(dc != 0)),
        None => assert!(transferring),
    }
}
