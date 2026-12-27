//! 決まった入力と性質で確かめる。

use super::{Corner, area, cut, inner, within_planes, within_view};
use crate::enable::{Cap, Enables};

fn at(x: f32, y: f32) -> Corner {
    Corner { clip: [x, y, 0.0, 1.0], color: [x; 4], eye: 0.0, fog: 1.0, coords: [0.0; 4], inner: [0.0; 6], edge: false, second: [0.0, 0.0, 0.0, 1.0] }
}

#[test]
fn polygons_are_cut_by_the_view() {
    let whole = [at(-0.5, -0.5), at(0.5, -0.5), at(0.0, 0.5)];
    let same = cut(&whole);
    assert_eq!((same.corners, same.crossings, same.changed), (whole.to_vec(), 0, false));
    let some = cut(&[at(0.0, 0.0), at(2.0, 0.0), at(0.0, 0.5)]);
    assert_eq!(some.corners.iter().map(|corner| (corner.clip[0], corner.clip[1], corner.color[0], corner.edge)).collect::<Vec<_>>(), [(0.0, 0.0, 0.0, false), (1.0, 0.0, 1.0, true), (1.0, 0.25, 1.0, false), (0.0, 0.5, 0.0, false)]);
    assert_eq!((some.crossings, some.changed), (2, true));
    assert!(cut(&[at(2.0, 0.0), at(3.0, 0.0), at(2.0, 1.0)]).corners.is_empty());
    // 凹んだ多角形は、一つの面を四度横切る。
    assert_eq!(cut(&[at(0.0, -0.5), at(2.0, -0.5), at(0.5, 0.0), at(2.0, 0.5), at(0.0, 0.5)]).crossings, 4);
}

#[test]
fn planes_cut_polygons_and_lines() {
    let mut enables = Enables::default();
    enables.switch(Cap::ClipPlane2, true);
    let planes = [[1.0, 0.0, 0.0, 0.0]; 6];
    assert_eq!(inner(enables, &planes, [-0.5, 0.0, 0.0, 1.0]), [0.0, 0.0, -0.5, 0.0, 0.0, 0.0]);
    let own = |x: f32, y: f32| Corner { inner: inner(enables, &planes, [x, y, 0.0, 1.0]), ..at(x, y) };
    assert_eq!([own(0.5, 1.0), own(-0.5, 0.0), own(0.5, 1.1)].map(|corner| corner.seen()), [true, false, false]);
    assert_eq!(cut(&[own(-0.5, 0.0), own(0.5, 0.0), own(0.5, 0.5)]).corners.len(), 4);
    let [a, b] = within_planes([own(-0.5, 0.0), own(1.5, 0.0)]).unwrap();
    assert_eq!((a.clip[0], b.clip[0]), (0.0, 1.5));
    assert_eq!(within_view([a, b]).unwrap()[1].clip[0], 1.0);
    assert_eq!((within_planes([own(-0.5, 0.0), own(-0.1, 0.0)]), within_view([own(1.5, 0.0), own(1.1, 0.0)])), (None, None));
}

#[test]
fn areas_tell_the_turn() {
    assert_eq!(area(&[at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)]), 1.0);
    assert_eq!(area(&[at(0.0, 1.0), at(1.0, 0.0), at(0.0, 0.0)]), -1.0);
}
