//! DC の残りの属性の証明。

use crate::windowed::Pane;
use super::{IcmError, IcmStep, Kept, Managed, asked_window, batch_step, icm_step, told_dimension, undrawable};
use crate::colorref::ColorRef;
use crate::colorspace::Transform;
use crate::cases::Gdi32Case;
use sake::win::error::WinError;
use crate::{Attributes, DcState, Hgdi, Hwnd, Surface, stock};
use crate::text::smooth::ChosenFont;

/// SetICMMode: 任意の状態と形と DC の様子で、次の状態は形か元の状態か OFF で、答えと最後のエラーは測ったとおり。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_icm_step() {
    let current: u32 = kani::any();
    kani::assume(current == 1 || current == 2 || current == 4);
    let managed = match kani::any::<u8>() {
        0 => Managed::Section,
        1 => Managed::Before,
        2 => Managed::First(Transform::Ready),
        3 => Managed::First(Transform::Named),
        4 => Managed::First(Transform::Denied),
        5 => Managed::First(Transform::Invalid),
        _ => Managed::First(Transform::Unmeasured),
    };
    let mode: u32 = kani::any();
    let Some(step) = icm_step(current, managed, mode) else {
        assert!(mode == 2 && current != 2 && managed == Managed::First(Transform::Unmeasured));
        return;
    };
    assert!(step.next == 1 || step.next == 2 || step.next == 4);
    match mode {
        3 => assert_eq!(step, IcmStep { next: current, answer: current, error: IcmError::Keep }),
        1 | 4 => assert_eq!(step, IcmStep { next: mode, answer: 1, error: IcmError::Keep }),
        2 if current == 2 => assert_eq!(step, IcmStep { next: 2, answer: 1, error: IcmError::Keep }),
        2 => {
            let works = managed != Managed::Section && managed != Managed::First(Transform::Invalid);
            assert_eq!((step.next, step.answer), if works { (2, 1) } else { (1, 0) });
            assert_eq!(step.error == IcmError::Keep, managed == Managed::Before);
            assert_eq!(step.error == IcmError::Set(WinError::SUCCESS), managed == Managed::First(Transform::Ready));
        }
        _ => assert_eq!(step, IcmStep { next: current, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) }),
    }
}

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

/// 描画を止める設定: 任意の向き・色の管理・色空間で、止めないのは向きが 0 か 8 で、色の管理が ON でないか標準の色空間のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_undrawable() {
    let (layout, icm, space): (u32, u32, u32) = kani::any();
    let attributes = Attributes { layout, icm, color_space: Hgdi(space), ..Attributes::INITIAL };
    let dc = DcState { surface: Surface::Screen, brush: Hgdi(0), place: sake_gdi32_core::placement::Placement::INITIAL, clip: None, system: None, palette: Hgdi(0), pen: crate::ChosenPen::new(Hgdi(0)), path: sake_raster::gdi::path::Bracket::None, attributes, font: ChosenFont::new(Hgdi(0)), narrowing: crate::Narrowing::Fixed };
    let expected = if layout != 0 && layout != 8 {
        Some(Gdi32Case::MirroredLayout)
    } else if icm == 2 && space != stock(20).0 {
        Some(Gdi32Case::ManagedColors)
    } else {
        None
    };
    assert_eq!(undrawable(&dc), expected);
}

/// 覚える属性: 任意の属性に任意の値を置くと、答えは前の値、読めるのは置いた値で、他の属性は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_kept_attributes() {
    let which = |number: u8| match number % 4 {
        0 => Kept::Brush,
        1 => Kept::Pen,
        2 => Kept::Layout,
        _ => Kept::Space,
    };
    let (brush, pen, layout, space, value): (u32, u32, u32, u32, u32) = kani::any();
    let before = Attributes { brush_color: ColorRef::new(brush), pen_color: ColorRef::new(pen), layout, color_space: Hgdi(space), ..Attributes::INITIAL };
    let (put, read): (u8, u8) = kani::any();
    kani::assume(put < 4 && read < 4);
    let mut after = before;
    assert_eq!(after.keep(which(put), value), before.kept(which(put)));
    assert_eq!(after.kept(which(read)), if read == put { value } else { before.kept(which(read)) });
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
