//! 決まった入力と性質で確かめる。

use sake_geom::Point;
use super::{Lift, Post, Sheet, Slant, Ties, Tilt, fixed, held, low, triangle};
use crate::format::Depth;
use crate::frame::Bounds;
use crate::shape::grid::{Spot, Sub};

const WHOLE: Bounds = Bounds { left: 0, right: 8, bottom: 0, top: 8 };

fn post(x: i64, y: i64, depth: f32) -> Post {
    Post { spot: Spot { x: Sub(x), y: Sub(y) }, depth }
}

fn drawn(posts: [Post; 3], bounds: Bounds) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    triangle(posts, (bounds, Ties::Generic), None, |x, y, _| out.push((x, y)));
    out
}

#[test]
fn centers_right_of_the_left_edge_are_drawn() {
    // 左の辺の上の中心は描かず、右の辺の上の中心は描く。下の辺の上は描き、上の辺の上は描かない。
    let (a, b, c, d) = (post(128, 128, 0.0), post(640, 128, 0.0), post(640, 640, 0.0), post(128, 640, 0.0));
    assert_eq!([drawn([a, b, c], WHOLE), drawn([a, c, d], WHOLE)].concat(), [(2, 1), (1, 0), (2, 0), (1, 1)]);
    assert_eq!(drawn([c, b, a], WHOLE), drawn([a, b, c], WHOLE));
    assert_eq!(drawn([a, b, c], Bounds { left: 2, right: 3, bottom: 0, top: 1 }), [(2, 0)]);
    assert!(drawn([a, b, post(900, 128, 0.0)], WHOLE).is_empty());
    assert_eq!((held(-3..2, 0..8), held(1 << 40..1 << 41, 0..8), held(3..1 << 40, 0..8)), (0..2, 8..8, 3..8));
}

#[test]
fn depths_walk_down_the_left_edge() {
    let posts = [post(0, 0, 0.0), post(1024, 0, 0.5), post(0, 1024, 0.0)];
    assert_eq!(Tilt::new(posts), Tilt { across: 0.125, up: 0.0 });
    assert_eq!(Tilt::new([post(0, 0, 0.0), post(9, 0, 1.0), post(4, 0, 0.0)]), Tilt { across: 0.0, up: 0.0 });
    let mut depths = Vec::new();
    let lift = Lift { factor: 1.0, units: 0.0 };
    triangle(posts, (WHOLE, Ties::Generic), Some(Slant { bits: Depth::Bits32, lift }), |x, y, depth| depths.push((x, y, depth.unwrap() >> 24)));
    // 半画素の 1/16 に、ずれの 1/8 を足す。
    assert_eq!(depths.iter().filter(|(_, y, _)| *y == 0).count(), 4);
    assert!(depths.iter().all(|(x, _, depth)| *depth == 0x30 + u64::from(*x) * 0x20));
    assert_eq!((fixed(1.0, Depth::Bits32), fixed(1.0, Depth::Bits16), fixed(-0.5, Depth::Bits32)), (0x8000_0000, 0x7fff_0000, 0xc000_0000));
    assert_eq!((low(-1), low(1 << 32), lift.of(Tilt { across: -2.0, up: 1.0 })), (u32::MAX, 0, 2.0));
}

#[test]
fn planes_pass_through_the_corners() {
    let spot = |x, y| Spot { x: Sub::center(x), y: Sub::center(y) };
    let sheet = Sheet::new([spot(0, 0), spot(4, 0), spot(0, 2)], [[0.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]]);
    assert_eq!([sheet.at(Point { x: 0, y: 0 }), sheet.at(Point { x: 4, y: 0 }), sheet.at(Point { x: 0, y: 2 }), sheet.at(Point { x: 1, y: 1 })], [[0.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.25, 0.5, 0.0, 0.75]]);
}

#[test]
fn shared_edges_belong_to_one_triangle() {
    // 中心が辺の上にある四角を二つの三角形に分ける。左と、`upper` の辺の画素を持つ。
    let (a, b, c, d) = (post(128, 128, 0.0), post(640, 128, 0.0), post(640, 640, 0.0), post(128, 640, 0.0));
    for (upper, rows) in [(true, [1, 2]), (false, [0, 1])] {
        let mut out = Vec::new();
        for posts in [[a, b, c], [a, c, d]] {
            triangle(posts, (WHOLE, Ties::Direct3d { upper }), None, |x, y, _| out.push((x, y)));
        }
        out.sort_unstable();
        assert_eq!(out, [(0, rows[0]), (0, rows[1]), (1, rows[0]), (1, rows[1])]);
    }
}
