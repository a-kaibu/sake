//! 規則を Windows 実機の格子 (guest/gdippath.golden) と照らす。

use crate::arithmetic::Arithmetic;
use super::spline::{Spline, Stretch};
use super::{CLOSE, KIND, Node, Path, START, admits, ellipse_points};
use crate::Point;
use crate::matrix::Matrix;
use crate::status::Status;
use proptest::prelude::*;
use sake_vector::real::Real;

const GOLDEN: &str = include_str!("../../../../guest/gdippath.golden");

/// ゲストの every_type の AROUND。
const AROUND: [[u8; 7]; 7] =
    [[0, 1, 1, 1, 1, 1, 1], [0, 3, 3, 3, 1, 1, 1], [0, 3, 3, 3, 3, 3, 3], [0, 1, 0x81, 0, 1, 0x81, 0], [0, 1, 0x81, 1, 1, 1, 1], [0, 1, 0x81, 3, 3, 3, 3], [0, 0x81, 0x81, 1, 0, 1, 1]];
/// ゲストの every_list の KINDS。
const KINDS: [u8; 6] = [0, 1, 3, 0x80, 0x81, 0x83];

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

/// 行の `f<状態>:` より後と同じ形の、道の中身。
fn row(path: &Path) -> String {
    let mut text = format!("f0:{:08x} n0:{:08x} t2: p2:", path.fill, path.nodes.len());
    if !path.nodes.is_empty() {
        text = format!("f0:{:08x} n0:{:08x} t0:", path.fill, path.nodes.len());
        for node in &path.nodes {
            text.push_str(&format!("{:02x}", node.kind));
        }
        text.push_str(" p0:");
        for node in &path.nodes {
            text.push_str(&format!(" {:08x} {:08x}", node.at.x.bits(), node.at.y.bits()));
        }
    }
    text
}

/// 一つの種類だけを全ての値にした 7 点の道と、短い道の種類の全ての並び。
#[test]
fn the_types_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines().filter_map(|line| line.strip_prefix("types ")) {
        let (place, counts) = line.split_once('=').unwrap();
        let (set, at) = place.split_once('.').unwrap();
        let mut types = AROUND[set.parse::<usize>().unwrap()];
        let at: usize = at.parse().unwrap();
        for (kind, count) in (0..=u8::MAX).zip(counts.chars()) {
            types[at] = kind;
            assert_eq!(if admits(&types) { '7' } else { '0' }, count, "{line} {kind}");
            rows += 1;
        }
    }
    let mut lists = GOLDEN.lines().skip_while(|line| !line.starts_with("lists ")).filter_map(|line| line.trim_start_matches("lists ").trim_start().split_once('='));
    for length in 1..6 {
        let total = 6_usize.pow(length);
        let mut answers = String::new();
        while answers.len() < total {
            answers.push_str(lists.next().unwrap().1);
        }
        for (list, answer) in answers.chars().enumerate() {
            let types: Vec<u8> = (0..length).rev().map(|at| KINDS[list / 6_usize.pow(at) % 6]).collect();
            assert_eq!(if admits(&types) { '1' } else { '0' }, answer, "{types:?}");
            rows += 1;
        }
    }
    assert_eq!(rows, 49 * 256 + 6 + 36 + 216 + 1296 + 7776);
}

/// 長方形と楕円の全ての行。
#[test]
fn the_shapes_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines() {
        let Some((call, answer)) = line.split_once('=') else { continue };
        let Some((name, place)) = call.split_once(' ') else { continue };
        let Ok(place) = <[&str; 4]>::try_from(place.split(' ').collect::<Vec<_>>()) else { continue };
        let place = place.map(|word| if name.ends_with("_i") { Real::from_int(hex(word).cast_signed()) } else { Real::from_bits(hex(word)) });
        let mut path = Path::new(0);
        let status = match name.trim_end_matches("_i") {
            "rectangle" => path.add_rectangle(place, Arithmetic::Nearest),
            "ellipse" => path.add_ellipse(place),
            _ => continue,
        };
        assert_eq!(format!("{} {}", status.code(), row(&path)), answer, "{call}");
        rows += 1;
    }
    assert_eq!(rows, 2 * (66 + 8));
}

proptest! {
    #[test]
    fn a_spline_passes_through_its_points(raw in proptest::collection::vec((-1000i32..1000, -1000i32..1000), 0..8), half in 0u32..4) {
        let points: Vec<Point> = raw.iter().map(|&(x, y)| Point { x: Real::from_int(x), y: Real::from_int(y) }).collect();
        let spline = Spline { points: &points, tension: Real::from_int(half.cast_signed()) * Real::HALF };
        let same = |made: &Point, want: &Point| made.x.bits() == want.x.bits() && made.y.bits() == want.y.bits();
        prop_assert_eq!(Stretch::whole(points.len()).is_some(), points.len() >= 2);
        if let Some(made) = Stretch::whole(points.len()).and_then(|stretch| spline.open(stretch)) {
            prop_assert_eq!(made.len(), points.len().saturating_sub(1).saturating_mul(3).saturating_add(1));
            prop_assert!(made.iter().step_by(3).zip(&points).all(|(made, want)| same(made, want)));
        }
        let closed = spline.closed();
        prop_assert_eq!(closed.is_some(), points.len() >= 3);
        if let Some(made) = closed {
            prop_assert_eq!(made.len(), points.len().saturating_mul(3).saturating_add(1));
            prop_assert!(made.iter().step_by(3).zip(points.iter().chain(&points)).all(|(made, want)| same(made, want)));
        }
        let mut path = Path::new(0);
        let added = Stretch::whole(points.len()).map_or(Status::InvalidParameter, |stretch| path.add_curve(&spline, stretch));
        prop_assert_eq!(added == Status::Ok, points.len() >= 2);
        prop_assert_eq!(path.add_closed_curve(&spline) == Status::Ok, points.len() >= 3);
    }

    #[test]
    fn an_ellipse_starts_and_ends_at_the_right_middle(x in -100i32..100, y in -100i32..100, width in 0i32..100, height in 0i32..100) {
        let points = ellipse_points([x, y, width, height].map(Real::from_int));
        prop_assert_eq!(points.first(), points.last());
    }
}

fn points(at: &[(i32, i32)]) -> Vec<Point> {
    at.iter().map(|&(x, y)| Point { x: Real::from_int(x), y: Real::from_int(y) }).collect()
}

fn started(path: &Path) -> usize {
    path.nodes.iter().filter(|node| node.kind & KIND == START).count()
}

proptest! {
    #[test]
    fn a_started_figure_begins_anew(at in proptest::collection::vec((-9i32..9, -9i32..9), 1..5)) {
        let mut path = Path::new(0);
        prop_assert_eq!(path.add_lines(&points(&at)), Status::Ok);
        path.start_figure();
        prop_assert_eq!(path.add_lines(&points(&at)), Status::Ok);
        prop_assert_eq!(started(&path), 2);
    }

    #[test]
    fn a_closed_path_starts_the_next_figure(at in proptest::collection::vec((-9i32..9, -9i32..9), 1..5)) {
        let mut path = Path::new(0);
        prop_assert_eq!(path.add_lines(&points(&at)), Status::Ok);
        path.close_figure();
        prop_assert!(path.is_closed());
        prop_assert_eq!(path.add_lines(&points(&at)), Status::Ok);
        prop_assert_eq!(path.nodes.len(), at.len().wrapping_mul(2));
        prop_assert_eq!(started(&path), 2);
    }

    #[test]
    fn closing_all_closes_every_figure(figures in 1usize..4, at in proptest::collection::vec((-9i32..9, -9i32..9), 2..5)) {
        let mut path = Path::new(0);
        for _ in 0..figures {
            path.start_figure();
            prop_assert_eq!(path.add_lines(&points(&at)), Status::Ok);
        }
        path.close_figures();
        prop_assert_eq!(path.nodes.iter().filter(|node| node.kind & CLOSE != 0).count(), figures);
    }

    #[test]
    fn lines_keep_their_points(at in proptest::collection::vec((-9i32..9, -9i32..9), 0..6)) {
        let mut path = Path::new(0);
        let status = path.add_lines(&points(&at));
        prop_assert_eq!(status == Status::Ok, !at.is_empty());
        prop_assert_eq!(path.points(), points(&at));
    }

    #[test]
    fn beziers_come_in_threes(at in proptest::collection::vec((-9i32..9, -9i32..9), 0..11)) {
        let mut path = Path::new(0);
        let status = path.add_beziers(&points(&at));
        prop_assert_eq!(status == Status::Ok, at.len() >= 4 && at.len().checked_rem(3) == Some(1));
        prop_assert_eq!(path.nodes.len(), if status == Status::Ok { at.len() } else { 0 });
    }
}

fn arc(at: (i32, i32, i32, i32), start: i32, sweep: i32) -> super::arc::Arc {
    let (x, y, width, height) = at;
    super::arc::Arc { rect: [x, y, width, height].map(Real::from_int), start: Real::from_int(start), sweep: Real::from_int(sweep) }
}

proptest! {
    #[test]
    fn a_full_turn_closes_the_arc(start in -720i32..720, sweep in -720i32..720) {
        prop_assert_eq!(arc((0, 0, 10, 10), start, sweep).closes(), sweep.unsigned_abs() >= 360);
    }

    #[test]
    fn an_arc_has_whole_beziers(width in -3i32..40, height in -3i32..40, start in -720i32..720, sweep in -720i32..720) {
        let points = arc((0, 0, width, height), start, sweep).points();
        prop_assert_eq!(points.is_some(), width > 0 && height > 0);
        let count = points.map_or(0, |points| points.len());
        prop_assert!(count == 0 || (count.checked_rem(3) == Some(1) && count <= 13));
    }
}

proptest! {
    #[test]
    fn a_pie_starts_at_the_center(width in 0i32..40, height in 1i32..40, start in -720i32..720, sweep in -359i32..360) {
        let mut pie = Path::new(0);
        let status = if width > 0 { Status::Ok } else { Status::InvalidParameter };
        prop_assert_eq!(pie.add_pie(&arc((0, 0, width, height), start, sweep)), status);
        let center = Point { x: Real::from_int(width) * Real::HALF, y: Real::from_int(height) * Real::HALF };
        prop_assert_eq!(pie.nodes.first().map(|node| node.at), Some(center));
        prop_assert!(pie.is_closed());
        let mut bare = Path::new(0);
        prop_assert_eq!(bare.add_arc(&arc((0, 0, width, height), start, sweep)), status);
        prop_assert_eq!(bare.is_closed(), false);
    }
}

proptest! {
    #[test]
    fn bounds_hold_every_point(values in prop::collection::vec((-100_i32..100, -100_i32..100), 0..6), shift in -50_i32..50) {
        let points: Vec<_> = values.iter().map(|&(x, y)| Point { x: Real::from_int(x), y: Real::from_int(y) }).collect();
        let mut path = Path::of(0, &points, &vec![1; points.len()]);
        path.fresh = true;
        let [x, y, width, height] = path.bounds(None);
        for at in &points {
            prop_assert!(x.at_most(at.x) && at.x.at_most(x + width) && y.at_most(at.y) && at.y.at_most(y + height));
        }
        let moved = path.bounds(Some(&Matrix::of([1, 0, 0, 1, shift, 0].map(Real::from_int))));
        let expected = if points.is_empty() { [x, y, width, height] } else { [x + Real::from_int(shift), y, width, height] };
        prop_assert_eq!(moved.map(Real::bits), expected.map(Real::bits));
    }
}

/// 図形ごとの区間 (真ならベジエ) と閉じるかから作る道。
fn figures() -> impl Strategy<Value = Path> {
    prop::collection::vec((prop::collection::vec(any::<bool>(), 0..4), any::<bool>()), 0..4).prop_map(|figures| {
        let mut path = Path::new(0);
        let mut count = 0_i32;
        let mut add = |path: &mut Path, kind: u8| {
            count = count.wrapping_add(1);
            path.nodes.push(Node { at: Point { x: Real::from_int(count), y: Real::from_int(count) }, kind });
        };
        for (parts, closed) in figures {
            add(&mut path, START);
            for bezier in parts {
                if bezier {
                    (0..3).for_each(|_| add(&mut path, 3));
                } else {
                    add(&mut path, 1);
                }
            }
            if closed && let Some(last) = path.nodes.last_mut() {
                last.kind |= CLOSE;
            }
        }
        path
    })
}

proptest! {
    #[test]
    fn reversing_twice_is_the_same_path(path in figures()) {
        let reversed = path.reversed().unwrap();
        prop_assert_eq!(reversed.nodes.len(), path.nodes.len());
        prop_assert_eq!(reversed.last_point(), path.nodes.first().map(|node| node.at));
        prop_assert_eq!(reversed.reversed(), Some(path));
    }

    #[test]
    fn an_added_path_keeps_its_points(first in figures(), second in figures(), connect: bool) {
        let mut joined = first.clone();
        joined.append(&second, connect);
        prop_assert!(joined.nodes.starts_with(&first.nodes));
        prop_assert!(joined.nodes.len() <= first.nodes.len().saturating_add(second.nodes.len()));
        prop_assert_eq!(joined.last_point(), second.last_point().or_else(|| first.last_point()));
    }
}
