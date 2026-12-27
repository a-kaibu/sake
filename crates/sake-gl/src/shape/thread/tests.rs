//! 決まった入力と性質で確かめる。

use super::{Dashes, End, Fleck, Phase, Step, flecks, specks, thickness, upper, within};
use crate::shape::smooth::{BIAS, Place};

fn at(x: f32, y: f32) -> Place {
    Place { x: BIAS + x, y: BIAS + y }
}

#[test]
fn threads_start_half_a_pixel_before() {
    let step = |along: f32| Step { at: [0, 0], along, aside: 0.0, fraction: 0 };
    assert_eq!([0.0, -0.5, -0.75, f32::NAN].map(|along| (step(along).is_ahead(), step(along).is_behind())), [(true, false), (false, true), (false, true), (false, false)]);
}

#[test]
fn threads_are_cut_by_the_view() {
    let end = |x: f32| End { clip: [x, 0.0, 0.0, 1.0], color: [x; 4] };
    assert_eq!(within([end(0.0), end(0.5)]), Some(([end(0.0), end(0.5)], [false, false])));
    assert_eq!(within([end(-3.0), end(1.0)]), Some(([end(-1.0), end(1.0)], [true, false])));
    assert_eq!((within([end(0.0), end(2.0)]).map(|(ends, cut)| (ends[1].clip[0], cut)), within([end(2.0), end(3.0)])), (Some((1.0, [false, true])), None));
    let corner = crate::shape::corner::Corner { clip: [1.0; 4], color: [0.5; 4], eye: 0.0, fog: 1.0, coords: [0.0; 4], inner: [0.0; 6], edge: true, second: [0.0, 0.0, 0.0, 1.0] };
    assert_eq!(End::new(&corner, [2.0, 4.0, 6.0, 8.0]).color, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn dashes_blend_neighbouring_bits() {
    let dashes = Dashes { pattern: 0b01, factor: 2, phase: Phase::default() };
    assert_eq!([dashes.keeps(0.0), dashes.keeps(1.5), dashes.keeps(2.0), dashes.keeps(2.5)], [1.0, 1.0, 0.5, 0.0]);
    let next = dashes.after(at(0.0, 0.0), at(3.0, 4.0));
    assert_eq!(next, Phase { position: 2, count: 1 });
    assert_eq!(super::length(at(0.0, 0.0), at(3.0, 4.0)), 5.0);
}

#[test]
fn threads_fade_at_their_sides() {
    assert_eq!([0.1, 1.06, 1.07, 20.0].map(thickness), [0.5, 1.0, 1.125, 10.0]);
    let mut seen = Vec::new();
    specks([at(1.5, 2.5), at(4.5, 2.5)], [[0.0; 4], [3.0, 0.0, 0.0, 3.0]], 1.0, None, |speck| seen.push((speck.x, speck.down, speck.color[0])));
    seen.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(seen, [(1, 2, 0.0), (2, 2, 1.0), (3, 2, 2.0), (4, 2, 3.0)]);
    for to in [at(1.5, 1.5), at(1.5, 6.5), at(6.0, 4.0), at(0.0, 0.0)] {
        let mut most = 0.0f32;
        specks([at(1.5, 1.5), to], [[1.0; 4]; 2], 2.0, None, |speck| most = most.max(speck.color[3]));
        assert!(most <= 1.0 && (most > 0.5) == (to != at(1.5, 1.5)));
    }
}

#[test]
fn thin_threads_split_two_pixels() {
    assert_eq!((super::split(BIAS + 3.25), upper(0x0012_3456)), ((40_963, 64), 0x12));
    let mut seen: Vec<Fleck> = Vec::new();
    flecks([at(0.5, 2.25), at(3.5, 2.25)], [[255.0; 4]; 2], 255.0, [8, 8], |fleck| seen.push(*fleck));
    assert_eq!(seen.iter().map(|fleck| (fleck.x, fleck.down, fleck.weight, fleck.alpha)).collect::<Vec<_>>(), [(0, 2, 191, 255), (0, 3, 64, 255), (1, 2, 191, 255), (1, 3, 64, 255), (2, 2, 191, 255), (2, 3, 64, 255)]);
    let mut count = 0;
    flecks([at(2.5, 7.75), at(2.5, 1.75)], [[255.0; 4]; 2], 255.0, [8, 8], |_| count += 1);
    assert_eq!(count, 12);
}
