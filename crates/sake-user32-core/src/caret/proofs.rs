//! 挿入点の長方形の、任意の状態についての性質。

use sake_geom::Point;
use sake_winapi::args::Hwnd;

use super::Caret;
use crate::cases::User32Case;

/// 任意の挿入点の長方形: 挿入点が無ければ無く、あってもコントロールが置いたままなら拒み、あれば位置から始まり、幅と高さは作ったときの値で 0 は 1。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_bounds() {
    let owner: Option<u32> = kani::any();
    let (x, y, size): (i32, i32, (u32, u32)) = (kani::any(), kani::any(), kani::any());
    let (placed, sized): (bool, bool) = (kani::any(), kani::any());
    let caret = Caret { owner: owner.map(Hwnd), at: placed.then_some(Point { x, y }), size: sized.then_some(size) };
    match caret.bounds() {
        Err(case) => assert!(case == User32Case::ControlCaret && owner.is_some() && !(placed && sized)),
        Ok(None) => assert!(owner.is_none()),
        Ok(Some((window, [left, top, right, bottom]))) => {
            assert_eq!(Some(window.0), owner);
            assert_eq!((left.cast_signed(), top.cast_signed()), (x, y));
            let grown = |from: u32, to: u32, asked: u32| to.wrapping_sub(from) == if asked == 0 { 1 } else { asked };
            assert!(grown(left, right, size.0) && grown(top, bottom, size.1));
        }
    }
}
