//! マウスの計算の証明 (docs/proofs.tsv)。

use super::{ScreenLength, Travel, absolute_pixel, unaccelerated};

/// 差は引いた所、和は足した所 (32 ビットで回る)。
#[kani::proof]
#[kani::unwind(1)]
fn user_travel_arithmetic() {
    let (first, second) = (Travel { x: kani::any(), y: kani::any(), wheel: kani::any() }, Travel { x: kani::any(), y: kani::any(), wheel: kani::any() });
    assert_eq!(first.and(second).since(first), second);
    assert_eq!(first.and(second.since(first)), second);
}

/// 全ての動き: 6 画素までは変わらず、越えれば向きを保って大きさが半分 (切り捨て) になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_unaccelerated() {
    let moved: i32 = kani::any();
    let read = unaccelerated(moved);
    if moved >= -6 && moved <= 6 {
        assert_eq!(read, moved);
    } else {
        assert_eq!(read.unsigned_abs(), moved.unsigned_abs() >> 1);
        assert_eq!(read < 0, moved < 0);
    }
}

/// 全ての座標と画面の長さ: 画素は、65536 に分けた画面でその座標の入る一つで、画面の内にある。
#[kani::proof]
#[kani::unwind(1)]
fn user_absolute_pixel() {
    let at: i32 = kani::any();
    let extent: i32 = kani::any();
    let answer = absolute_pixel(at, ScreenLength(extent));
    assert_eq!(answer.is_some(), at >= 0 && at <= 65535);
    if let Some(pixel) = answer {
        let product = i64::from(at) * i64::from(extent);
        assert!(i64::from(pixel) * 65536 <= product && product < (i64::from(pixel) + 1) * 65536);
    }
}
