//! 家族の規則の証明: 兄弟の辿り方と点の動かし方。

use super::super::Hwnd;
use super::{moved_points, sibling};

/// 三つの子のどれからでも、次と前は並びの隣で、端の先は無い。
#[kani::proof]
#[kani::unwind(4)]
fn user_family_sibling_step() {
    let children = [Hwnd(kani::any()), Hwnd(kani::any()), Hwnd(kani::any())];
    kani::assume(children[0] != children[1] && children[1] != children[2] && children[0] != children[2]);
    let at: usize = kani::any();
    kani::assume(at < 3);
    let cmd: u32 = kani::any();
    let got = sibling(&children, children[at], cmd);
    match cmd {
        0 => assert_eq!(got, Some(Some(children[0]))),
        1 => assert_eq!(got, Some(Some(children[2]))),
        2 => assert_eq!(got, Some(if at < 2 { Some(children[at + 1]) } else { None })),
        3 => assert_eq!(got, Some(if at > 0 { Some(children[at - 1]) } else { None })),
        _ => assert_eq!(got, None),
    }
}

/// 一つの点の x と y は差だけ (折り返して) 動く。
#[kani::proof]
#[kani::unwind(3)]
fn user_family_points_moved() {
    let x: i32 = kani::any();
    let y: i32 = kani::any();
    let dx: i32 = kani::any();
    let dy: i32 = kani::any();
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&x.to_le_bytes());
    bytes[4..].copy_from_slice(&y.to_le_bytes());
    let moved = moved_points(&bytes, dx, dy);
    assert_eq!(moved.len(), 8);
    let got_x = i32::from_le_bytes([moved[0], moved[1], moved[2], moved[3]]);
    let got_y = i32::from_le_bytes([moved[4], moved[5], moved[6], moved[7]]);
    assert_eq!(got_x, x.wrapping_add(dx));
    assert_eq!(got_y, y.wrapping_add(dy));
}
