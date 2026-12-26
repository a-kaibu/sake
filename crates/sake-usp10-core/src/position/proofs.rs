//! 塊の中の境目と半分の証明。

use super::{beyond_middle, half, within};

/// 塊の境目は 0 から幅まで後ろへ進み、最初は 0、最後は幅になること。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_cluster_edges() {
    let (width, part, chars): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(chars != 0 && part < chars);
    let edge = |part: u8| within(i32::from(width), i32::from(part), i32::from(chars)).unwrap_or(i32::MIN);
    assert_eq!(edge(0), 0);
    assert_eq!(edge(chars), i32::from(width));
    assert!(0 <= edge(part) && edge(part) <= edge(part + 1) && edge(part + 1) <= i32::from(width));
}

/// 塊の中の位置は、塊の中の文字の前か後ろの半分に入り、答えた半分はその位置を含むこと。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_cluster_halves() {
    let (width, at, chars): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(width != 0 && at < width && chars != 0);
    let (width, at, chars) = (i32::from(width), i32::from(at), i32::from(chars));
    let Some((char, trailing)) = half(at, width, chars) else { unreachable!("8 ビットの値は収まる") };
    assert!(0 <= char && char < chars && matches!(trailing, 0 | 1));
    let halves = char * 2 + trailing;
    assert!(halves * width <= at * chars * 2 && at * chars * 2 < (halves + 1) * width);
}

/// 幅の中の位置は、並びの向きによらず画面の左から測った半分に入り、ちょうど真ん中は左の半分に入ること。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_middle_is_on_the_left() {
    let (left, width): (i32, i32) = (kani::any(), kani::any());
    kani::assume(0 <= left && left <= width);
    let on_left = i64::from(left) * 2 <= i64::from(width);
    assert_eq!(beyond_middle(left, width, false), !on_left);
    assert_eq!(beyond_middle(width - left, width, true), on_left);
}
