//! アイコンの画素。

use proptest::prelude::*;

use super::{Shown, made_of, shown};
use crate::iconres::Icons as _;
use crate::captionicons::CaptionIcons;
use crate::cases::User32Case;
use crate::cursors::calls::{SharedCursors, SharedHandles};
use crate::cursors::{ARROW, Cursor, Cursors, Hcursor, Picture, Xor};
use crate::iconinfo::Reading;

const SHARED: SharedHandles = SharedHandles { icons: SharedCursors { first: 0x0001_0005, count: 2 }, cursors: SharedCursors { first: 0x0001_0009, count: 2 } };

fn reading<'a>(cursors: &'a Cursors, made: &'a CaptionIcons) -> Reading<'a> {
    Reading { cursors, made, shared: SHARED, arrow: Hcursor(SHARED.cursors.first) }
}

fn icon(and: Vec<u8>, xor: Xor) -> Cursor {
    Cursor { hot: sake_geom::Point { x: 0, y: 0 }, size: sake_geom::Size { width: 8, height: 1 }, and, xor, odd: false }
}

#[test]
fn only_icons_with_colors_have_pixels() {
    let mut cursors = Cursors::default();
    let made = CaptionIcons::default();
    let cursor = cursors.insert(icon(vec![0, 0], Xor::Solid(vec![0; 8]))).unwrap();
    let mono = cursors.create_icon(Picture::Indirect(icon(vec![0, 0], Xor::Mono(vec![0, 0])))).unwrap();
    let folder = cursors.create_icon(Picture::Folder).unwrap();
    let of = |handle| shown(&reading(&cursors, &made), handle);
    for handle in [cursor, mono, Hcursor(SHARED.cursors.first), Hcursor(SHARED.cursors.first + 2)] {
        assert_eq!(of(handle), Ok(Shown::Plain));
    }
    for handle in [folder, ARROW, Hcursor(SHARED.icons.first)] {
        assert_eq!(of(handle), Err(User32Case::SystemCursorPlanes));
    }
    assert_eq!(of(Hcursor(0x1234_5678)), Ok(Shown::Nothing));
}

proptest! {
    #[test]
    fn masked_pixels_are_clear_and_the_rest_are_opaque(mask: u8, texels in proptest::collection::vec(any::<u32>(), 8)) {
        let mut cursors = Cursors::default();
        let made = CaptionIcons::default();
        let handle = cursors.create_icon(Picture::Indirect(icon(vec![mask, 0], Xor::Color(texels.clone())))).unwrap();
        let argb: Vec<u32> = texels.iter().enumerate().map(|(x, texel)| if mask & (0x80 >> x) == 0 { texel | 0xff00_0000 } else { 0 }).collect();
        prop_assert_eq!(shown(&reading(&cursors, &made), handle), Ok(Shown::Colored { size: sake_geom::Size { width: 8, height: 1 }, argb }));
    }

    #[test]
    fn an_icon_made_from_pixels_shows_the_opaque_ones(pargb in proptest::collection::vec(any::<u32>(), 10)) {
        let mut cursors = Cursors::default();
        let made = CaptionIcons::default();
        let size = sake_geom::Size { width: 5, height: 2 };
        let handle = cursors.keep(true, made_of(size, pargb.clone())).unwrap();
        let argb: Vec<u32> = pargb.iter().map(|texel| if texel >> 24 == 0xff { *texel } else { 0 }).collect();
        prop_assert_eq!(shown(&reading(&cursors, &made), Hcursor(handle)), Ok(Shown::Colored { size, argb }));
    }
}
