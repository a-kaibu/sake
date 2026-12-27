//! 画面の外のウィンドウの計算の証明 (docs/proofs.tsv)。

use sake_geom::Size;

use super::{Sizes, Sizing, sizing};

/// 同じ大きさは同じ、枠より大きい別の大きさは変える、枠の中に収まる大きさと負の大きさはクライアントが残らない。
/// 任意の枠・クライアント・渡した大きさ (ウィンドウの幅と高さは座標の差なので 2^31 より小さい)。
#[kani::proof]
#[kani::unwind(1)]
fn user_offscreen_sizing() {
    let [width, height, inner_width, inner_height]: [u32; 4] = kani::any();
    let (cx, cy): (i32, i32) = kani::any();
    kani::assume(width < 1 << 31 && height < 1 << 31 && inner_width <= width && inner_height <= height);
    let (left_over, top_over) = (i64::from(cx) - i64::from(width - inner_width), i64::from(cy) - i64::from(height - inner_height));
    let expected = if i64::from(cx) == i64::from(width) && i64::from(cy) == i64::from(height) {
        Sizing::Same
    } else if left_over > 0 && top_over > 0 {
        Sizing::Resized
    } else {
        Sizing::Emptied
    };
    assert!(sizing(Sizes { now: Size { width, height }, client: Size { width: inner_width, height: inner_height } }, Size { width: cx, height: cy }) == expected);
}
