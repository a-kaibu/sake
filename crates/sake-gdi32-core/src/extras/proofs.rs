//! 原点と束ねる数と覚え書きの大きさの証明。

use super::{asked_window, batch_step, told_dimension};
use crate::dc::Hgdi;
use crate::state::Surface;
use crate::windowed::Pane;
use sake_winapi::args::Hwnd;

/// GdiSetBatchLimit: 1 から 20 の数からは必ず 1 から 20 の数になり、範囲の外の数では変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_batch_step() {
    let current: u32 = kani::any();
    kani::assume(current >= 1 && current <= 20);
    let limit: u32 = kani::any();
    let (next, answer) = batch_step(current, limit);
    assert!(next >= 1 && next <= 20);
    if limit > 20 {
        assert_eq!((next, answer), (current, 0));
    } else {
        assert_eq!(answer, current);
        assert_eq!(next, if limit == 0 { 20 } else { limit });
    }
}

/// ビットマップの覚え書きの大きさは、覚えていれば任意のその値、覚えていなければ (0, 0)。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_bitmap_dimension() {
    let size: [i32; 2] = kani::any();
    assert_eq!(told_dimension(Some(&size)), size);
    assert_eq!(told_dimension(None), [0, 0]);
}

/// 画面とビットマップの DC の原点は (0, 0)、ウィンドウの DC の原点はそのウィンドウに聞く。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_surface_origin() {
    let handle: u32 = kani::any();
    assert_eq!(asked_window(Surface::Screen), None);
    assert_eq!(asked_window(Surface::Bitmap(Hgdi(handle))), None);
    assert_eq!(asked_window(Surface::Window(Hwnd(handle))), Some(Pane::Client(Hwnd(handle))));
    assert_eq!(asked_window(Surface::Frame(Hwnd(handle))), Some(Pane::Whole(Hwnd(handle))));
}
