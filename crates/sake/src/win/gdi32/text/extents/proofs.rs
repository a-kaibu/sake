//! 文字列の寸法の純な規則の証明。

use super::{fitting, stepped};

/// 任意の幅と間隔で、幅のある字は必ず 1 画素以上進み、幅の無い字は間隔が負なら進まず、足した値がそのまま終わりになること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_steps() {
    let (end, width, extra): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(width >= 0);
    if let Some(next) = stepped(end, width, extra) {
        assert!(width == 0 || next > end);
        assert!(width != 0 || extra >= 0 || next == end);
        assert!(extra < 0 || i64::from(next) == i64::from(end) + i64::from(width) + i64::from(extra));
    }
}

/// 任意の三つの幅で、収まる数より前の字は全て収まり、その次の字は収まらないこと。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_text_fit() {
    let ends: [i64; 3] = kani::any();
    let most: i32 = kani::any();
    let count = fitting(&ends, most);
    assert!(count <= 3);
    for (at, end) in ends.iter().enumerate() {
        if at < count {
            assert!(*end <= i64::from(most));
        }
        if at == count {
            assert!(*end > i64::from(most));
        }
    }
}
