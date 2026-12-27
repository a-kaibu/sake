use super::{Advanced, Ruler, Widths};
use crate::font::cells::Cells;
use proptest::prelude::*;
use sake_vector::real::Real;

proptest! {
    #[test]
    fn an_advance_moves_forward(size in 1i32..200, from in -500i32..500, width in 0i64..5000, laid: bool) {
        let ruler = Ruler { size: Real::from_int(size), cells: Cells { em: 16, ascent: 12, descent: 4, line: 16 }, typographic: true };
        let widths = if laid { Widths::Laid } else { Widths::Designed };
        let end = ruler.ahead(Real::from_int(from), Advanced { width, widths, dots: Real::ONE });
        let forward = Real::from_int(from).at_most(end);
        prop_assert!(forward);
    }

    #[test]
    fn tab_stops_do_not_go_back(size in 1i32..200, first in 0i32..500, widths in prop::collection::vec(0i32..500, 0..8)) {
        let ruler = Ruler { size: Real::from_int(size), cells: Cells { em: 16, ascent: 12, descent: 4, line: 16 }, typographic: true };
        let widths: Vec<Real> = widths.into_iter().map(Real::from_int).collect();
        let tabs = ruler.stops(Real::from_int(first), &widths).unwrap();
        prop_assert_eq!(tabs.stops.len(), widths.len());
        let ordered = tabs.stops.is_sorted();
        prop_assert!(ordered);
        prop_assert!(tabs.last >= 0);
    }
}
