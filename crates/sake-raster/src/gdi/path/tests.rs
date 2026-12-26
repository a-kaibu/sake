use crate::geom::Point;
use crate::gdi::plane::Frame;
use super::super::figure::{Figure, Segment, Spot, whole};
use super::super::wide::{Cap, Join, Nib};
use super::{Bracket, Recording, nearest};

fn finished(record: impl FnOnce(&mut Recording)) -> Vec<((i64, i64), u8)> {
    let mut bracket = Bracket::default();
    bracket.begin();
    record(bracket.recording().unwrap());
    assert!(bracket.end());
    pixels(&bracket)
}

/// 画素の点へ丸めた、パスの点と型。
fn pixels(bracket: &Bracket) -> Vec<((i64, i64), u8)> {
    bracket.finished().unwrap().points().into_iter().map(|(at, kind)| (nearest(at), kind)).map(|(Point { x, y }, kind)| ((x, y), kind)).collect()
}

fn spot(x: i64, y: i64) -> Spot {
    whole(Point { x, y })
}

fn line(x: i64, y: i64) -> [Segment; 1] {
    [Segment::Line(spot(x, y))]
}

#[test]
fn a_moved_position_starts_a_figure() {
    let mut bracket = Bracket::default();
    bracket.begin();
    for (from, to) in [((2, 2), (3, 2)), ((3, 2), (4, 2))] {
        bracket.lift();
        bracket.recording().unwrap().extend(spot(from.0, from.1), line(to.0, to.1));
    }
    bracket.lift();
    let record = bracket.recording().unwrap();
    record.add(Figure::polyline(&[spot(6, 6), spot(7, 6)], false));
    record.extend(spot(7, 6), line(8, 6));
    record.extend(spot(8, 7), line(9, 9));
    bracket.lift();
    assert!(bracket.end());
    assert_eq!(pixels(&bracket), [((2, 2), 6), ((3, 2), 2), ((3, 2), 6), ((4, 2), 2), ((6, 6), 6), ((7, 6), 2), ((8, 6), 2), ((8, 7), 6), ((9, 9), 2)]);
}

#[test]
fn lines_continue_the_figure_that_ends_here() {
    let points = finished(|record| {
        record.close();
        record.add(Figure::polyline(&[spot(0, 0), spot(4, 0)], false));
        record.extend(spot(4, 0), line(4, 4));
        record.close();
        record.close();
        record.extend(spot(4, 4), [Segment::Curve([spot(5, 5), spot(6, 6), spot(7, 5)])]);
    });
    assert_eq!(points, [((0, 0), 6), ((4, 0), 2), ((4, 4), 3), ((4, 4), 6), ((5, 5), 4), ((6, 6), 4), ((7, 5), 4)]);
}

#[test]
fn points_round_to_the_nearest_pixel() {
    let points = finished(|record| record.add(Figure::polyline(&[(7, -8), (8, -9), (24, 23)], true)));
    assert_eq!(points, [((0, 0), 6), ((1, -1), 2), ((2, 1), 3)]);
}

#[test]
fn only_an_open_bracket_ends() {
    let mut bracket = Bracket::default();
    assert!(!bracket.end());
    bracket.begin();
    assert!(bracket.recording().is_some() && bracket.finished().is_none());
    assert!(bracket.end());
    assert!(!bracket.end());
    assert!(bracket.recording().is_none() && bracket.finished().is_some());
}

#[test]
fn curves_fill_between_pixels() {
    use super::{Loops, Path};
    use crate::gdi::region::Area;

    assert_eq!(Path::default().loops(), None);
    let corners = [spot(1, 1), spot(9, 1), spot(5, 9)];
    let line = Path { figures: Figure::polyline(&corners, false).into_iter().collect() };
    let curve = Path { figures: Frame::of_pixels(Area { left: 1, top: 1, right: 9, bottom: 8 }, crate::gdi::arc::Reach::Framed, crate::gdi::arc::Turn::Counterclockwise).and_then(|frame| Figure::ellipse(&frame)).into_iter().collect() };
    assert_eq!(line.loops(), Some(Loops::Pixels(vec![vec![(1, 1), (9, 1), (5, 9)]])));
    assert!(matches!(curve.loops(), Some(Loops::Fixed(_))));
    for path in [line, curve] {
        let loops = path.loops().unwrap();
        let rows = loops.rows(false, 0..20);
        assert!(!rows.is_empty());
        assert_eq!(loops.region(false).points(), &crate::gdi::region::Region::of_rows(&rows));
    }
}

#[test]
fn widening_closes_every_loop() {
    let mut bracket = Bracket::default();
    bracket.begin();
    let record = bracket.recording().unwrap();
    record.extend(spot(2, 2), line(9, 5));
    record.close();
    record.add(Figure::polyline(&[spot(3, 3), spot(8, 3), spot(8, 9)], false));
    assert!(bracket.end());
    bracket.finished_mut().unwrap().widen(&Nib::new(3, Cap::Flat, Join::Bevel)).unwrap();
    let figures = bracket.finished().unwrap().figures();
    assert_eq!(figures.len(), 3);
    assert!(figures.iter().all(|figure| figure.closed && !figure.segments.is_empty()));
}
