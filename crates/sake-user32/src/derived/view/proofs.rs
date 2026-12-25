//! 棒が要るかと、書体の無い欄に入るかの Kani の検証。

use super::{MARGIN, TALL_ROW, needs_bar, roomy};

#[kani::proof]
#[kani::unwind(1)]
fn user_view_needs_bar() {
    let (height, client): (i32, i32) = (kani::any(), kani::any());
    kani::assume(client > 0);
    assert_eq!(needs_bar(height, client), match i64::from(height) - i64::from(client) {
        0.. => Some(true),
        -1 => None,
        _ => Some(false),
    });
}

/// 入ると決めた文書は、その幅と、行ごとに [`TALL_ROW`] の高さで、本当に中に入る。
#[kani::proof]
#[kani::unwind(1)]
fn user_view_roomy() {
    let (rows, widest, width, height): (i32, i32, i32, i32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(rows > 0 && widest >= 0 && width > 0 && height > 0);
    let inside = i64::from(widest) + 2 * i64::from(MARGIN) <= i64::from(width) && i64::from(rows) * i64::from(TALL_ROW) < i64::from(height);
    assert_eq!(roomy(rows, widest, width, height), inside);
}
