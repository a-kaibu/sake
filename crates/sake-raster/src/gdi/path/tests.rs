use sake_geom::FillRule;
use proptest::prelude::*;

use crate::geom::Point;
use crate::gdi::scan;
use crate::gdi::plane::Frame;
use super::super::figure::{Figure, Segment, Spot, whole};
use super::super::wide::{Cap, Join, Nib};
use super::{Bracket, Loops, Path, Recording, nearest};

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
    use crate::gdi::region::Area;

    assert_eq!(Path::default().loops(), None);
    let corners = [spot(1, 1), spot(9, 1), spot(5, 9)];
    let line = Path { figures: Figure::polyline(&corners, false).into_iter().collect() };
    let curve = Path { figures: Frame::of_pixels(Area { left: 1, top: 1, right: 9, bottom: 8 }, crate::gdi::arc::Reach::Framed, crate::gdi::arc::Turn::Counterclockwise).and_then(|frame| Figure::ellipse(&frame)).into_iter().collect() };
    assert_eq!(line.loops(), Some(Loops::Pixels(vec![vec![(1, 1), (9, 1), (5, 9)]])));
    assert!(matches!(curve.loops(), Some(Loops::Fixed(_))));
    for path in [line, curve] {
        let loops = path.loops().unwrap();
        let rows = loops.rows(FillRule::Alternate, 0..20);
        assert!(!rows.is_empty());
        assert_eq!(loops.region(FillRule::Alternate).points(), &crate::gdi::region::Region::of_rows(&rows));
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

/// 小さい格子の点 (同じ点が何度も現れる)。
fn dots(most: i64) -> impl Strategy<Value = Spot> {
    (0..most, 0..most).prop_map(|(x, y)| spot(x, y))
}

/// 記録への一つの操作。
#[derive(Clone, Debug)]
enum Act {
    Begin,
    End,
    Take,
    Lift,
    Close,
    Extend(Spot, Vec<Spot>),
    Add(Vec<Spot>),
}

fn acts() -> impl Strategy<Value = Act> {
    prop_oneof![
        1 => Just(Act::Begin),
        1 => Just(Act::End),
        1 => Just(Act::Take),
        2 => Just(Act::Lift),
        2 => Just(Act::Close),
        8 => (dots(2), prop::collection::vec(dots(2), 1..3)).prop_map(|(from, to)| Act::Extend(from, to)),
        2 => prop::collection::vec(dots(2), 0..3).prop_map(Act::Add),
    ]
}

/// 記録の模型: 輪郭ごとの点の列と閉じたか、続けられないか、開いているか・終わったか。
#[derive(Default)]
struct Model {
    figures: Vec<(Vec<Spot>, bool)>,
    lifted: bool,
    open: bool,
    done: bool,
}

/// 点 `at` に最も近い、折れ線 `spots` の上の点までの距離 (1/16 画素)。
fn distance((x, y): Spot, spots: &[Spot]) -> f64 {
    let real = |value: i64| f64::from(i32::try_from(value).unwrap());
    let [x, y] = [x, y].map(real);
    spots.windows(2).map(|pair| {
        let [ax, ay, bx, by] = [pair[0].0, pair[0].1, pair[1].0, pair[1].1].map(real);
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx * dx + dy * dy;
        let along = if length == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0) };
        libm::hypot(ax + along * dx - x, ay + along * dy - y)
    }).fold(f64::INFINITY, f64::min)
}

/// 点 `at` を塗るか: 左へ延びる半直線が切る辺を数える (辺の上の点は、右の縁では塗らない)。
fn covered((x, y): Spot, loops: &[Vec<Spot>], rule: FillRule) -> bool {
    let mut turns = 0i64;
    for corners in loops {
        for (at, from) in corners.iter().enumerate() {
            let to = corners.get(at.wrapping_add(1)).unwrap_or(&corners[0]);
            let (low, high, sign) = if from.1 < to.1 { (from, to, 1) } else { (to, from, -1) };
            // 切る所の横の位置が x 以下 (分母を払って比べる)。
            let cut = low.0.wrapping_mul(high.1.wrapping_sub(low.1)).wrapping_add(high.0.wrapping_sub(low.0).wrapping_mul(y.wrapping_sub(low.1)));
            if low.1 <= y && y < high.1 && cut <= x.wrapping_mul(high.1.wrapping_sub(low.1)) {
                turns = turns.wrapping_add(if rule == FillRule::Winding { sign } else { 1 });
            }
        }
    }
    if rule == FillRule::Winding { turns != 0 } else { turns & 1 != 0 }
}

/// 行の並びが塗る画素か。
fn lit(rows: &crate::gdi::Rows, (x, y): (i64, i64)) -> bool {
    rows.iter().any(|(row, spans)| *row == y && spans.iter().any(|(from, to)| (*from..*to).contains(&x)))
}

proptest! {
    /// 記録は、操作の列をそのまま輪郭の列にしたものと同じ。開いている間だけ記録し、終わった後だけパスがある。
    #[test]
    fn a_recording_follows_its_model(acts in prop::collection::vec(acts(), 1..30)) {
        let mut bracket = Bracket::default();
        let mut model = Model::default();
        for act in acts {
            match act {
                Act::Begin => {
                    bracket.begin();
                    model = Model { open: true, ..Model::default() };
                }
                Act::End => {
                    prop_assert_eq!(bracket.end(), model.open);
                    if model.open {
                        (model.open, model.done) = (false, true);
                    }
                }
                Act::Take => {
                    prop_assert_eq!(bracket.take().is_some(), model.done);
                    if model.done {
                        model = Model::default();
                    }
                }
                Act::Lift => {
                    bracket.lift();
                    model.lifted = true;
                }
                Act::Close => {
                    if let Some(record) = bracket.recording() {
                        record.close();
                        if let Some(last) = model.figures.last_mut() {
                            last.1 = true;
                        }
                    }
                }
                Act::Extend(from, to) => {
                    if let Some(record) = bracket.recording() {
                        record.extend(from, to.iter().copied().map(Segment::Line));
                        let goes_on = !model.lifted && model.figures.last().is_some_and(|(spots, closed)| !closed && spots.last() == Some(&from));
                        if !goes_on {
                            model.figures.push((vec![from], false));
                        }
                        model.figures.last_mut().unwrap().0.extend(to);
                        model.lifted = false;
                    }
                }
                Act::Add(spots) => {
                    if let Some(record) = bracket.recording() {
                        record.add(Figure::polyline(&spots, false));
                        if !spots.is_empty() {
                            model.figures.push((spots, false));
                            model.lifted = false;
                        }
                    }
                }
            }
            if !model.open {
                model.lifted = false;
            }
            prop_assert_eq!(bracket.records(), model.open);
            prop_assert_eq!(bracket.finished_mut().map(|path| path.clone()), bracket.finished().cloned());
            prop_assert_eq!(bracket.finished().is_some(), model.done);
            if let Some(path) = bracket.finished() {
                let made: Vec<(Vec<Spot>, bool)> = path.figures().iter().map(|figure| (figure.corners(), figure.closed)).collect();
                prop_assert_eq!(&made, &model.figures);
            }
        }
    }

    /// 輪は輪郭の角で、画素に揃っていれば画素の番地になる。塗る画素は、辺を数えて決めた画素と同じ。
    #[test]
    fn loops_fill_what_counting_edges_fills(figures in prop::collection::vec(prop::collection::vec((0..192i64, 0..192i64), 1..6), 0..4), aligned: bool, rule in prop::sample::select(&FillRule::EACH)) {
        let figures: Vec<Vec<Spot>> = figures.into_iter().map(|spots| spots.into_iter().map(|(x, y)| if aligned { (x & !15, y & !15) } else { (x, y) }).collect()).collect();
        let path = Path { figures: figures.iter().filter_map(|spots| Figure::polyline(spots, true)).collect() };
        let Some(loops) = path.loops() else {
            prop_assert!(figures.is_empty());
            return Ok(());
        };
        let whole = figures.iter().flatten().all(|(x, y)| (x | y).trailing_zeros() >= 4);
        prop_assert_eq!(&loops, &if whole { Loops::Pixels(figures.iter().map(|spots| spots.iter().map(|(x, y)| (x >> 4, y >> 4)).collect()).collect()) } else { Loops::Fixed(figures.clone()) });
        let rows = scan::polygon_rows(&figures, rule, -2..14);
        prop_assert_eq!(&loops.rows(rule, -2..14), &rows);
        for (y, x) in (-2..14i64).flat_map(|y| (-2..14i64).map(move |x| (y, x))) {
            prop_assert_eq!(lit(&rows, (x, y)), covered((x << 4, y << 4), &figures, rule), "({}, {})", x, y);
        }
    }

    /// 丸いペンで太らせたパスは、線から半分の幅より近い画素を全て塗り、遠い画素を塗らない (境の一画素は問わない)。
    #[test]
    fn a_round_pen_covers_what_is_near_the_line(spots in prop::collection::vec(dots(24), 2..5), width in 2..9u32, closed: bool) {
        prop_assume!(spots.windows(2).all(|pair| pair[0] != pair[1]) && spots.first() != spots.last());
        let figure = Figure::polyline(&spots, closed).unwrap();
        let line = figure.outline();
        let nib = Nib::new(width, Cap::Round, Join::Round);
        let mut path = Path { figures: vec![figure.clone()] };
        path.widen(&nib).unwrap();
        prop_assert_eq!(path.figures().iter().map(Figure::corners).collect::<Vec<_>>(), nib.trace(&figure).unwrap());
        let rows = path.loops().unwrap().rows(FillRule::Winding, -8..32);
        let half = f64::from(width) * 8.0;
        for (y, x) in (-8..32i64).flat_map(|y| (-8..32i64).map(move |x| (y, x))) {
            let far = distance((x << 4, y << 4), &line);
            if (far - half).abs() > 16.0 {
                prop_assert_eq!(lit(&rows, (x, y)), far < half, "({}, {}) は線から {}", x, y, far);
            }
        }
    }
}
