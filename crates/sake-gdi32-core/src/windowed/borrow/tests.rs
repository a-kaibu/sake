//! 親の面を借りる子の DC の性質。

use proptest::prelude::*;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_winapi::args::Hwnd;

use super::{Borrowing, WindowSurfaces};
use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::state::{ChosenFont, DcState, Made, Surface};
use crate::dc::brush_origin::BrushOrigin;
use crate::surface::{Area, Region};
use crate::windowed::{Pane, Reach};

const PARENT: Hwnd = Hwnd(1);
const CHILD: Hwnd = Hwnd(2);

fn family(x: i32, y: i32) -> WindowSurfaces {
    let mut surfaces = WindowSurfaces::new(Screen::default());
    surfaces.open(PARENT, None, Rect { left: 100, top: 100, right: 400, bottom: 300 }, Reach::Shown);
    let client = Rect { left: x.wrapping_add(100), top: y.wrapping_add(100), right: x.wrapping_add(150), bottom: y.wrapping_add(120) };
    surfaces.open(CHILD, Some(PARENT), client, Reach::Shown);
    surfaces
}

proptest! {
    #[test]
    fn a_borrowing_child_draws_within_its_parent(x in 0i32..250, y in 0i32..180) {
        let mut surfaces = family(x, y);
        prop_assert_eq!(surfaces.borrowing(CHILD), None);
        prop_assert_eq!(surfaces.reach_of(CHILD), surfaces.area(Pane::Client(CHILD)));
        prop_assert!(!surfaces.lends_to(CHILD));
        surfaces.lend_to(CHILD, Some(PARENT));
        prop_assert!(surfaces.lends_to(CHILD));
        let borrowing = Borrowing { into: PARENT, by: Point { x, y } };
        prop_assert_eq!(surfaces.borrowing(CHILD), Some(borrowing));
        let reach = surfaces.reach_of(CHILD);
        let (x, y) = (i64::from(x), i64::from(y));
        prop_assert_eq!(reach, Area { left: x.wrapping_neg(), top: y.wrapping_neg(), right: 300_i64.wrapping_sub(x), bottom: 200_i64.wrapping_sub(y) });
        let moved = WindowSurfaces::moved_to_lender(borrowing, &Region::rect(reach));
        prop_assert_eq!(moved.bounds(), Some(surfaces.area(Pane::Client(PARENT))));
        surfaces.show(CHILD, Reach::Hidden);
        prop_assert_eq!(surfaces.borrowing(CHILD), None);
    }

    #[test]
    fn a_displaced_brush_tiles_from_the_moved_origin((x, y) in (-100i32..100, -100i32..100), (across, down) in (-100i32..100, -100i32..100)) {
        let origin = BrushOrigin::INITIAL.placed([x, y]);
        let moved = origin.displaced([across, down]);
        prop_assert_eq!(moved.told(), origin.told());
        prop_assert_eq!(moved.used(), [x.wrapping_add(across), y.wrapping_add(down)]);
    }
}

proptest! {
    #[test]
    fn a_displaced_state_draws_on_the_lender((across, down) in (-1000i32..1000, -1000i32..1000), (x, y) in (-1000i64..1000, -1000i64..1000)) {
        let by = sake_raster::geom::Point { x: across, y: down };
        let mut state = DcState::new(Made { surface: Surface::Window(CHILD), brush: Hgdi(1), palette: Hgdi(2), pen: ChosenPen::new(Hgdi(3)), attributes: Attributes::new(Hgdi(4)), font: ChosenFont::new(Hgdi(5)), system: None });
        state.land((x, y));
        let lent = state.lent(PARENT, by);
        prop_assert_eq!(lent.surface(), Surface::Window(PARENT));
        prop_assert_eq!(lent.place().map().shift(), Some(sake_raster::geom::Point { x: i64::from(across), y: i64::from(down) }));
        prop_assert_eq!(lent.place().start(), crate::placement::Start::Device((x.wrapping_add(i64::from(across).wrapping_mul(16)), y.wrapping_add(i64::from(down).wrapping_mul(16)))));
        prop_assert_eq!(lent.attributes.brush_origin().used(), [across, down]);
    }
}
