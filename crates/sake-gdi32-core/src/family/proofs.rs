//! ハンドルの番号の証明。

use crate::dc::Hgdi;

use super::*;

/// ハンドルから読む種類は、登録のときに番号へ入れた種類で、違う登録の番号は種類によらず重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_handle_families() {
    let any = || match kani::any::<u8>() % 7 {
        0 => Family::Dc,
        1 => Family::Bitmap,
        2 => Family::Brush,
        3 => Family::Palette,
        4 => Family::Region,
        5 => Family::Other,
        _ => Family::ExtPen,
    };
    let (left, right) = (any(), any());
    let (first, second): (u16, u16) = (kani::any(), kani::any());
    let handle = |at: u16, family: Family| Hgdi(FIRST_HANDLE + u32::from(at) * HANDLE_STEP + family.bits());
    assert_eq!(Family::from_handle(handle(first, left)), Some(left));
    assert_eq!(handle(first, left) == handle(second, right), first == second && left == right);
    assert_eq!(Handles::FIRST.coming(left), Some(handle(0, left)));
    let after = Handles::FIRST.advanced().unwrap();
    assert_eq!(after.coming(right), Some(handle(1, right)));
    assert!(after.covers(handle(0, left)) && !after.covers(handle(1, right)));
    let word: u32 = kani::any();
    if let Some(family) = Family::from_handle(Hgdi(word)) {
        assert_eq!(word % HANDLE_STEP, family.bits());
    }
}

/// システムの色のブラシのハンドルは、番号ごとに違い、標準のオブジェクトの範囲の中にある。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_brush_handles() {
    let (left, right): (u8, u8) = (kani::any(), kani::any());
    let handle = system_brush_handle(left).0;
    assert!(handle >= SYSTEM_BRUSH_BASE && handle < FIRST_HANDLE && SYSTEM_BRUSH_BASE > STOCK_BASE);
    assert_eq!(handle == system_brush_handle(right).0, left == right);
}
