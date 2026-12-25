use super::super::figure::{Figure, Segment, whole};
use super::{Bracket, Recording};

fn finished(record: impl FnOnce(&mut Recording)) -> Vec<((i64, i64), u8)> {
    let mut bracket = Bracket::default();
    bracket.begin();
    record(bracket.recording().unwrap());
    assert!(bracket.end());
    bracket.finished().unwrap().points()
}

#[test]
fn a_lone_point_is_replaced() {
    let points = finished(|record| {
        record.move_to(whole((1, 1)));
        record.move_to(whole((2, 2)));
        record.extend(whole((9, 9)), [Segment::Line(whole((3, 2)))]);
        record.move_to(whole((5, 5)));
        record.replace(Figure::polyline(&[whole((6, 6)), whole((7, 6))], false).unwrap());
        record.move_to(whole((8, 8)));
    });
    assert_eq!(points, [((2, 2), 6), ((3, 2), 2), ((6, 6), 6), ((7, 6), 2)]);
}

#[test]
fn lines_continue_the_open_figure() {
    let points = finished(|record| {
        record.close();
        record.extend(whole((0, 0)), [Segment::Line(whole((4, 0)))]);
        record.extend(whole((9, 9)), [Segment::Line(whole((4, 4)))]);
        record.close();
        record.close();
        record.extend(whole((4, 4)), [Segment::Curve([whole((5, 5)), whole((6, 6)), whole((7, 5))])]);
    });
    assert_eq!(points, [((0, 0), 6), ((4, 0), 2), ((4, 4), 3), ((4, 4), 6), ((5, 5), 4), ((6, 6), 4), ((7, 5), 4)]);
}

#[test]
fn points_round_to_the_nearest_pixel() {
    let points = finished(|record| record.add(Figure::polyline(&[(7, -8), (8, -9), (24, 23)], true).unwrap()));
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
