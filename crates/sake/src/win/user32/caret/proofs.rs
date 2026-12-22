//! 挿入点の移り変わりの、任意の状態についての性質。

use super::super::{Hwnd, Point};
use super::Caret;

/// 任意の挿入点: 作り直しも壊すことも位置を変えず、動かせるのは挿入点があるときだけ。壊れるウィンドウの挿入点だけが消える。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_keeps_its_place() {
    let owner: Option<u32> = kani::any();
    let before = Caret { owner: owner.map(Hwnd), at: if kani::any() { Some(Point { x: kani::any(), y: kani::any() }) } else { None } };
    let (window, to) = (Hwnd(kani::any()), Point { x: kani::any(), y: kani::any() });
    let mut created = before;
    created.create(window);
    assert_eq!(created, Caret { owner: Some(window), at: before.at });
    let mut placed = before;
    assert_eq!(placed.place(to), owner.is_some());
    assert_eq!(placed, Caret { owner: before.owner, at: if owner.is_some() { Some(to) } else { before.at } });
    let mut destroyed = before;
    assert_eq!(destroyed.destroy(), owner.is_some());
    assert_eq!(destroyed, Caret { owner: None, at: before.at });
    let mut yielded = before;
    yielded.yield_to_control();
    assert_eq!(yielded, Caret { owner: None, at: None });
    let mut forgotten = before;
    forgotten.forget(window);
    assert_eq!(forgotten, if before.owner == Some(window) { Caret { owner: None, at: before.at } } else { before });
}
