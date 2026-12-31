//! 描画を止める設定の証明。

use sake_gdi32_core::dc::Value;
use super::default_color_space;
use sake_gdi32_core::canvas::undrawable;
use crate::cases::Gdi32Case;
use crate::{Attributes, DcState, Hgdi, Surface, stock};
use sake_gdi32_core::state::{ChosenFont, Made};

/// 描画を止める設定: 任意の向き・色の管理・色空間で、止めないのは向きが 0 か 8 で、色の管理が ON でないか標準の色空間のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_undrawable() {
    let (layout, icm, space): (u32, u32, u32) = kani::any();
    let mut attributes = Attributes::new(Hgdi(space));
    attributes.replace(Value::Layout, layout);
    attributes.set_icm(icm);
    let dc = DcState::new(Made { surface: Surface::Screen, brush: Hgdi(0), palette: Hgdi(0), pen: crate::ChosenPen::new(Hgdi(0)), attributes, font: ChosenFont::new(Hgdi(0)), system: None });
    let expected = if layout != 0 && layout != 8 {
        Some(Gdi32Case::MirroredLayout)
    } else if icm == 2 && space != stock(20).0 {
        Some(Gdi32Case::ManagedColors)
    } else {
        None
    };
    assert_eq!(undrawable(&dc, default_color_space()), expected);
}
