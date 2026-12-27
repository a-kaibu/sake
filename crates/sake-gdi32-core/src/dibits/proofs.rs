use sake_geom::Size;

use super::{Asked, Direction, transfer_rows};
use crate::surface::{Depth, Layout};

/// 写す行の数: 始めの走査線から画像の上の端までに収め、上から下の SetDIBits だけが渡した行の数をバッファの行の数にする。
/// 任意の画像の高さ・始めの走査線・行の数・向き。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dibits_rows() {
    let (height, start, lines): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (read, down): (bool, bool) = (kani::any(), kani::any());
    let direction = if read { Direction::Read } else { Direction::Write };
    let Some(layout) = Layout::new(Size { width: 1, height: if down { -1 } else { 1 } }, Depth::Rgb32) else { unreachable!() };
    let (count, rows) = transfer_rows(direction, layout, Asked { height, start, lines });
    assert!(count <= lines && u64::from(start) + u64::from(count) <= u64::from(height.max(start)));
    assert!(count == lines || u64::from(start) + u64::from(count) == u64::from(height) || (count == 0 && start >= height));
    assert_eq!(rows, if !read && down { lines } else { count });
}
