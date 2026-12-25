//! 読み方の性質。

use sake_image::{Format, Size, Turn};

use super::Plan;

/// 任意の大きさ。
fn any_size() -> Size {
    Size { width: kani::any(), height: kani::any() }
}

/// 読みは源の矩形の行を、上から一度ずつ覆う。
#[kani::proof]
#[kani::unwind(20)]
fn turned_reads_cover_every_row() {
    let under = any_size();
    kani::assume(under.width <= 16 && under.height <= 16);
    let plan = Plan::new(Turn::of_options(kani::any()), Format::Gray8, [0, 0, kani::any::<u8>().into(), kani::any::<u8>().into()], under);
    kani::assume(plan.from.size.height <= 16 && plan.from.size.width <= 16);
    let mut done = 0;
    let mut rows = 0_u32;
    while let Ok(Some(piece)) = plan.piece(done) {
        assert_eq!(piece.rect.y, plan.from.y.wrapping_add(rows));
        rows += piece.rect.size.height;
        done = plan.after(done, piece);
    }
    assert_eq!(rows, plan.from.size.height);
}
