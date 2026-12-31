use proptest::prelude::*;
use sake_raster::gdi::figure::whole;
use sake_raster::geom::Point;

use super::*;

proptest! {
    /// 線と移動だけの列は全部足せ、線の数は線の種類の数に等しい。
    #[test]
    fn every_line_becomes_one_segment(types in proptest::collection::vec(prop_oneof![Just(MOVE), Just(LINE), Just(LINE | CLOSE)], 0..12)) {
        let spots: Vec<Spot> = (0..types.len()).map(|_| whole(Point { x: 1, y: 2 })).collect();
        let mut bracket = Bracket::default();
        bracket.begin();
        let ran = walk(bracket.recording().expect("記録"), whole(Point { x: 0, y: 0 }), &spots, &types);
        prop_assert!(matches!(ran, Walked::Ran(_)));
        bracket.end();
        let segments: usize = bracket.finished().expect("パス").figures().iter().map(|figure| figure.segments.len()).sum();
        prop_assert_eq!(segments, types.iter().filter(|kind| **kind != MOVE).count());
    }

    /// 使えない種類に当たれば偽。
    #[test]
    fn an_unknown_type_stops_the_run(kind in any::<u8>().prop_filter("使える種類", |kind| ![MOVE, LINE, LINE | CLOSE, BEZIER].contains(kind))) {
        let mut bracket = Bracket::default();
        bracket.begin();
        let spot = whole(Point { x: 1, y: 1 });
        let ran = walk(bracket.recording().expect("記録"), spot, &[spot], &[kind]);
        prop_assert_eq!(ran, Walked::Stopped);
    }
}
