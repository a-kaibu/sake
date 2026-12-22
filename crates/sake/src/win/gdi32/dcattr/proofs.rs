//! DC の残りの属性の証明。

use super::{IcmStep, batch_step, icm_step, undrawable};
use crate::win::cases::Gdi32Case;
use crate::win::error::WinError;
use crate::win::gdi32::{Attributes, DcState, Hgdi, Surface, stock};

/// SetICMMode: 任意の状態と形で、次の状態は形か元の状態で、最後のエラーは測ったとおり。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_icm_step() {
    let current: u32 = kani::any();
    kani::assume(current == 1 || current == 2 || current == 4);
    let standard: bool = kani::any();
    let mode: u32 = kani::any();
    let step = icm_step(current, standard, mode);
    assert!(step.next == 1 || step.next == 2 || step.next == 4);
    let expected = match mode {
        3 => IcmStep { next: current, answer: current, error: None },
        1 | 4 => IcmStep { next: mode, answer: 1, error: None },
        2 if current == 2 => IcmStep { next: 2, answer: 1, error: None },
        2 if standard => IcmStep { next: 2, answer: 1, error: Some(WinError::SUCCESS) },
        2 => IcmStep { next: 2, answer: 1, error: Some(WinError::ACCESS_DENIED) },
        _ => IcmStep { next: current, answer: 0, error: Some(WinError::INVALID_PARAMETER) },
    };
    assert_eq!(step, expected);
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
    let dc = DcState { surface: Surface::Screen, brush: Hgdi(0), viewport: (0, 0), window: (0, 0), clip: None, system: None, palette: Hgdi(0), pen: Hgdi(0), attributes, font: Hgdi(0) };
    let expected = if layout != 0 && layout != 8 {
        Some(Gdi32Case::MirroredLayout)
    } else if icm == 2 && space != stock(20).0 {
        Some(Gdi32Case::ManagedColors)
    } else {
        None
    };
    assert_eq!(undrawable(&dc), expected);
}
