//! 面の表の試験: 子が親の面に描く場所と、見せた面と、ホストへ渡す画素。

mod agrees;
mod model;

use super::Pane;
use super::{Reach, WindowSurfaces};
use crate::surface::{Area, Region};
use sake_geom::Rect;
use sake_host::Shown;
use sake_host::screen::Screen;
use sake_raster::drawing::Drawing;
use sake_winapi::args::Hwnd;

/// 長方形 (左, 上, 幅, 高さ)。
const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect<i32> {
    Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
}

/// 幅 3・高さ 2 の親と、その二列目からの幅 `width`・高さ 1 の子。
fn parent_and_child(width: i32) -> WindowSurfaces {
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    surfaces.open(Hwnd(2), None, rect(10, 20, 3, 2), Reach::Hidden);
    surfaces.open(Hwnd(4), Some(Hwnd(2)), rect(12, 20, width, 1), Reach::Hidden);
    surfaces
}

/// 子に描いた画素は、いちばん上の親の面の子の所に入り、親をホストへ見せるときに一度だけ渡る。親の外と拒んだ描き方は残らない。
#[test]
fn a_child_draws_on_the_surface_the_host_sees() {
    let mut surfaces = parent_and_child(2);
    assert_eq!(surfaces.take_drawn(Hwnd(2)), None);
    assert_eq!(surfaces.draw(Hwnd(4), |pixels| { pixels.fill(9); Err::<(), u8>(7) }), Some(Err(7)));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), None);
    assert_eq!(surfaces.draw(Hwnd(4), |pixels| { *pixels = vec![5; 8]; Ok::<(), u8>(()) }), Some(Ok(())));
    assert_eq!(surfaces.pixels_in(Pane::Client(Hwnd(4)), 0..8), Some(vec![5, 5, 5, 5, 0, 0, 0, 0]));
    assert_eq!((surfaces.pixels_in(Pane::Client(Hwnd(4)), 2..6), surfaces.pixels_in(Pane::Client(Hwnd(6)), 0..1)), (Some(vec![5, 5, 0, 0]), None));
    let mut expected = vec![0; 24];
    expected[8..12].fill(5);
    assert_eq!(surfaces.take_drawn(Hwnd(2)), Some(Shown::Pixels(expected)));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), None);
    assert_eq!(surfaces.draw(Hwnd(6), |_| Ok::<(), u8>(())), None);
    // 全ての画素を直に書く道も、同じ面の同じ所に書いて印を付ける。子の二行目は親の面の外なので呼ばれない。
    let mut calls = Vec::new();
    assert_eq!(surfaces.cover(Hwnd(4), |row, left, pixels| { calls.push((row, left, pixels.len())); pixels.fill(6); }), Some(()));
    let mut expected = vec![0; 24];
    expected[8..12].fill(6);
    assert_eq!((surfaces.take_drawn(Hwnd(2)), calls), (Some(Shown::Pixels(expected)), vec![(0, 0, 4)]));
    assert_eq!(surfaces.cover(Hwnd(2), |_, _, pixels| pixels.fill(1)), Some(()));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![1; 24])));
    assert_eq!(surfaces.cover(Hwnd(6), |_, _, _| {}), None);
}

/// 見せた面は命令の列のままホストへ渡り、読むか書くときに初めて塗る。子に見せた面は親の面の子の所に入る。大きさの違う画面は長さを合わせる。
#[test]
fn a_hung_drawing_is_painted_when_read() {
    let mut surfaces = parent_and_child(1);
    let filled = |width, height, color| {
        let mut drawing = Drawing::new(sake_raster::geom::Size { width, height }, false);
        drawing.fill(Rect { left: 0, top: 0, right: u32::from(width), bottom: u32::from(height) }, color);
        Shown::Drawing(Box::new(drawing.shown()))
    };
    assert_eq!(surfaces.hang(Hwnd(6), filled(3, 2, 1)), None);
    assert_eq!(surfaces.hang(Hwnd(2), filled(3, 2, 0xFF03_0201)), Some(()));
    let shown = surfaces.take_drawn(Hwnd(2)).unwrap();
    assert!(matches!(shown, Shown::Drawing(_)));
    assert_eq!((shown.bytes(), &*shown.pixels()), (24, [1, 2, 3, 0].repeat(6).as_slice()));
    assert_eq!(shown.clone().sized(24), shown);
    assert_eq!(shown.sized(28), Shown::Pixels([[1, 2, 3, 0].repeat(6), vec![0; 4]].concat()));
    assert_eq!(Shown::Pixels(vec![1; 8]).sized(4), Shown::Pixels(vec![1; 4]));
    assert_eq!(surfaces.pixels_in(Pane::Client(Hwnd(2)), 0..24), Some([1, 2, 3, 0].repeat(6)));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), None);
    assert_eq!(surfaces.hang(Hwnd(2), filled(3, 2, 0)), Some(()));
    assert_eq!(surfaces.hang(Hwnd(4), filled(1, 1, 5)), Some(()));
    let mut expected = vec![0; 24];
    expected[8] = 5;
    assert_eq!(surfaces.take_drawn(Hwnd(2)), Some(Shown::Pixels(expected)));
}

/// 見せた後で場所か大きさの変わった面は、描いてあれば同じ画素をもう一度渡し、描いていなければ渡さない。
#[test]
fn a_moved_form_is_shown_again() {
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    surfaces.open(Hwnd(2), None, rect(0, 0, 1, 1), Reach::Hidden);
    surfaces.redraw_same(Hwnd(2));
    surfaces.redraw_same(Hwnd(4));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), None);
    assert_eq!(surfaces.draw(Hwnd(2), |pixels| { pixels.fill(7); Ok::<(), u8>(()) }), Some(Ok(())));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![7; 4])));
    surfaces.redraw_same(Hwnd(2));
    assert_eq!(surfaces.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![7; 4])));
}

/// 領域は画面と一緒に長方形の並びで渡り、変えると描いてある画素をもう一度見せる。子は持たない。
#[test]
fn a_shape_travels_with_the_screen() {
    let mut surfaces = parent_and_child(4);
    assert_eq!(surfaces.draw(Hwnd(2), |pixels| { pixels.fill(7); Ok::<(), u8>(()) }), Some(Ok(())));
    assert!(surfaces.take_drawn(Hwnd(2)).is_some());
    let shape = Region::rect(Area { left: 1, top: 0, right: 3, bottom: 1 });
    surfaces.shape(Hwnd(2), Some(shape.clone()));
    assert_eq!(surfaces.outline(Hwnd(2)), Some(Box::from([rect(1, 0, 2, 1)])));
    assert!(surfaces.take_drawn(Hwnd(2)).is_some());
    surfaces.shape(Hwnd(4), Some(shape.clone()));
    assert_eq!(surfaces.shaped(Hwnd(4)), None);
    surfaces.shape(Hwnd(2), None);
    assert_eq!(surfaces.outline(Hwnd(2)), None);
}

proptest::proptest! {
    /// 最上位の面を親の下に移すと、親の面に描き、親をホストへ見せる。
    #[test]
    fn an_adopted_surface_draws_on_its_parent(value in 1u8..) {
        let mut surfaces = parent_and_child(2);
        surfaces.open(Hwnd(6), None, rect(12, 20, 2, 1), Reach::Hidden);
        surfaces.adopt(Hwnd(6), Hwnd(2));
        proptest::prop_assert_eq!(surfaces.draw(Hwnd(6), |pixels| { pixels.fill(value); Ok::<(), u8>(()) }), Some(Ok(())));
        proptest::prop_assert_eq!(surfaces.pixels_in(Pane::Client(Hwnd(6)), 0..4), Some(vec![value; 4]));
        proptest::prop_assert_eq!(surfaces.take_drawn(Hwnd(6)), None);
        proptest::prop_assert!(surfaces.take_drawn(Hwnd(2)).is_some());
    }
}
