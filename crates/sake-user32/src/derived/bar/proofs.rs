//! 棒のつまみの Kani の検証。

use super::{Extent, gray, thumb};

#[kani::proof]
#[kani::unwind(1)]
fn user_bar_thumb() {
    let (height, max, page): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let level: u8 = kani::any();
    let color = gray(level);
    assert!(color.red == level && color.green == level && color.blue == level);
    let (height, max, page) = (u32::from(height), u32::from(max), u32::from(page));
    match thumb(height, Extent { max, page }) {
        None => assert!(height < 51 || page > max),
        Some(length) => {
            assert!(height >= 51 && page <= max && length >= 17 && length <= height - 34);
            let exact = (height - 34) * page;
            assert!(length == 17 || (2 * length - 1) * (max + 1) <= 2 * exact + 1);
            assert!(2 * exact <= (2 * length + 1) * (max + 1));
        }
    }
}
