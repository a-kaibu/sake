//! 挿入点の移り変わりの、任意の状態についての性質。

use super::super::{Hwnd, Point};
use super::Caret;
use crate::win::cases::User32Case;

/// 任意の挿入点: 作り直しも壊すことも位置を変えず、動かせるのは挿入点があるときだけ。壊れるウィンドウの挿入点だけが消える。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_keeps_its_place() {
    let owner: Option<u32> = kani::any();
    let before = Caret { owner: owner.map(Hwnd), at: if kani::any() { Some(Point { x: kani::any(), y: kani::any() }) } else { None }, size: kani::any() };
    let size: (u32, u32) = kani::any();
    let (window, to) = (Hwnd(kani::any()), Point { x: kani::any(), y: kani::any() });
    let mut created = before;
    created.create(window, size);
    assert_eq!(created, Caret { owner: Some(window), at: before.at, size: Some(size) });
    let mut placed = before;
    assert_eq!(placed.place(to), owner.is_some());
    assert_eq!(placed, Caret { owner: before.owner, at: if owner.is_some() { Some(to) } else { before.at }, size: before.size });
    let mut destroyed = before;
    assert_eq!(destroyed.destroy(), owner.is_some());
    assert_eq!(destroyed, Caret { owner: None, at: before.at, size: before.size });
    let mut yielded = before;
    yielded.yield_to_control();
    assert_eq!(yielded, Caret { owner: None, at: None, size: None });
    let mut forgotten = before;
    forgotten.forget(window);
    assert_eq!(forgotten, if before.owner == Some(window) { Caret { owner: None, at: before.at, size: before.size } } else { before });
}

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

/// HideCaret・ShowCaret の答え: 任意の挿入点とウィンドウで、挿入点が無ければ拒み、在れば持つウィンドウだけが真。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_held() {
    let owner: Option<u32> = kani::any();
    let caret = Caret { owner: owner.map(Hwnd), at: Some(Point { x: kani::any(), y: kani::any() }), size: None };
    let hwnd: u32 = kani::any();
    assert_eq!(caret.held(Hwnd(hwnd)), owner.map(|owner| owner == hwnd));
}
