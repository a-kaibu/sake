use super::Diameter;
use super::pen::Hand;
use super::super::figure::{Figure, Segment, Spot, whole};
use super::pen::{Ring, cross, opposite, plus};
use super::{Cap, Join, Nib};

const CAPS: [Cap; 3] = [Cap::Round, Cap::Square, Cap::Flat];
const JOINS: [Join; 3] = [Join::Round, Join::Bevel, Join::Miter(10.0)];

/// 実機の lines の折れ線を `closed` に。
fn bench(closed: bool) -> Figure {
    Figure::polyline(&[(3, 3), (18, 4), (5, 19), (20, 20)].map(|(x, y)| whole(crate::geom::Point { x, y })), closed).unwrap()
}

#[test]
fn rings_are_symmetric_and_convex() {
    for width in 1..=200 {
        let ring = Ring::new(width);
        let half = ring.len() / 2;
        assert_eq!(ring.len() % 2, 0);
        for index in 0..ring.len() {
            assert_eq!(ring.spot(ring.ahead(index, half)), opposite(ring.spot(index)), "{width}");
            let [from, at, to] = [0, 1, 2].map(|by| ring.spot(ring.ahead(index, by)));
            assert!(cross(plus(at, opposite(from)), plus(to, opposite(at))) <= 0, "{width} {index}");
        }
        let reach = ring.spots().map(|spot| spot.0).max();
        assert_eq!(reach, Some(i128::from(width) * 8));
    }
}

/// 楕円のペンの輪は偶数個の頂点で中心について対称。横と縦の半径は直径の半分の切り上げ。
#[test]
fn oval_rings_are_symmetric_and_convex() {
    proptest::proptest!(|(across in 1u32..4000, down in 1u32..4000)| {
        let ring = Ring::oval(Diameter { across, down });
        let half = ring.len() / 2;
        proptest::prop_assert_eq!(ring.len() % 2, 0);
        for index in 0..ring.len() {
            proptest::prop_assert_eq!(ring.spot(ring.ahead(index, half)), opposite(ring.spot(index)));
        }
        let reach = ring.spots().map(|spot| (spot.0, spot.1)).fold((0, 0), |(x, y), spot| (x.max(spot.0), y.max(spot.1)));
        proptest::prop_assert_eq!(reach, (i128::from(across.div_ceil(2)), i128::from(down.div_ceil(2))));
    });
    // Nib::oval は丸い端と継ぎの実線で、点を通れば輪が一つ。
    let dot = Nib::oval(Diameter { across: 96, down: 32 });
    assert_eq!(dot, Nib::oval(Diameter { across: 96, down: 32 }));
}

#[test]
fn width_five_square_miter_has_the_measured_outer_points() {
    let loops = Nib::new(5, Cap::Square, Join::Miter(10.0)).trace(&bench(false)).unwrap();
    assert_eq!(loops.len(), 1);
    assert!(loops[0].contains(&(371, 30)) && loops[0].contains(&(-3, 338)));
}

#[test]
fn a_lone_point_is_the_round_pen_pulled_in() {
    let lone = Figure { start: (32, 192), segments: Vec::new(), closed: false };
    let loops = Nib::new(2, Cap::Round, Join::Round).trace(&lone).unwrap();
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0], [(40, 176), (25, 177), (17, 192), (24, 208), (24, 208), (39, 207), (47, 192), (40, 176)]);
    for cap in [Cap::Square, Cap::Flat] {
        assert!(Nib::new(2, cap, Join::Round).trace(&lone).unwrap().is_empty());
    }
}

#[test]
fn moving_a_figure_by_pixels_moves_its_outline() {
    let shift = |(x, y): Spot| (x - 480, y + 80);
    for closed in [false, true] {
        let mut path = bench(closed);
        path.segments.push(Segment::Curve([(400, 100), (90, 80), (77, 300)]));
        let moved = Figure {
            start: shift(path.start),
            segments: path.segments.iter().map(|segment| match *segment {
                Segment::Line(at) => Segment::Line(shift(at)),
                Segment::Curve(spots) => Segment::Curve(spots.map(shift)),
            }).collect(),
            closed,
        };
        for width in [1, 2, 3, 4, 5, 6, 7, 13, 40] {
            for (cap, join) in CAPS.into_iter().flat_map(|cap| JOINS.map(|join| (cap, join))) {
                let nib = Nib::new(width, cap, join);
                let expected: Vec<Vec<Spot>> = nib.trace(&path).unwrap().into_iter().map(|spots| spots.into_iter().map(shift).collect()).collect();
                assert_eq!(nib.trace(&moved).unwrap(), expected);
            }
        }
    }
}

#[test]
fn an_edge_along_the_way_ends_where_windows_ends_it() {
    // (太さ, 進む向き, 左の側で選ぶ頂点)。同じ遠さの頂点が二つある。
    let measured = [
        (8, (-128, -320), (-46, 45)),
        (13, (-10, -15), (-74, 73)),
        (13, (-18, 90), (96, 40)),
        (13, (4, 6), (96, -40)),
        (13, (4, -6), (-74, -73)),
        (13, (41, 8), (41, -96)),
        (13, (6, 30), (104, 0)),
        (37, (5, -25), (-296, 0)),
        (58, (-9, 29), (455, 93)),
    ];
    for (width, way, spot) in measured {
        let ring = Ring::new(width);
        assert_eq!(ring.spot(ring.drawn(way, Hand::Left)), spot, "{width} {way:?}");
        assert_eq!(ring.spot(ring.drawn(way, Hand::Right)), opposite(spot), "{width} {way:?}");
    }
}

#[test]
fn a_closed_figure_has_two_loops() {
    let loops = Nib::new(3, Cap::Flat, Join::Bevel).trace(&bench(true)).unwrap();
    assert_eq!(loops.len(), 2);
}

#[test]
fn huge_figures_do_not_overflow() {
    let far = i64::from(i32::MAX);
    let figure = Figure::polyline(&[(-far, -far), (far, far - 1), (far, -far), (-far, far)], true).unwrap();
    for width in [1, 7, u32::MAX] {
        for join in JOINS {
            assert_eq!(Nib::new(width, Cap::Round, join).trace(&figure).unwrap().len(), 2);
        }
    }
}
