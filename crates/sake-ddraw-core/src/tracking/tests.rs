//! クリップの状態と統計の試験。値は guest/d3d6count.golden のもの。

use proptest::prelude::*;

use super::*;

const WHOLE: [u32; 4] = [0, 0, 16, 16];
/// 何も描いていない状態。
const UNDRAWN: Status = (0x01ff_f000, [0x4500_0000, 0, 0x4500_0000, 0]);

fn vertex(x: f32, y: f32, z: f32) -> ClipVertex {
    // w が 1 の、箱が (-1, 1, 2, 2) のビューポートの切り取る座標。
    ClipVertex { x: f32::midpoint(x, 1.0), y: f32::midpoint(y, 1.0), z, w: 1.0, color: 0, specular: 0, tu: 0, tv: 0 }
}

fn projected(status: Status, figures: &[&[ClipVertex]]) -> Status {
    let screen = Screen::early(&[0, 0, 16, 16, 0, 0]);
    after_projected(status, (figures, &[]), (screen, WHOLE), true)
}

fn extents((_, bits): Status) -> [f32; 4] {
    bits.map(f32::from_bits)
}

#[test]
fn placed_vertices_keep_their_own_positions() {
    let status = after_screen(UNDRAWN, &[[20.0, 2.0], [28.0, 2.0], [20.0, 9.0]], WHOLE, Tracked { codes: true, extents: true });
    assert_eq!(status.0, 0x0100_2002);
    assert_eq!(extents(status), [20.0, 28.0, 2.0, 9.0]);
}

#[test]
fn a_figure_wholly_outside_leaves_only_the_empty_box() {
    let above = [vertex(-0.5, 2.0, 0.5), vertex(0.5, 2.0, 0.5), vertex(0.0, 3.0, 0.5)];
    let status = projected(UNDRAWN, &[&above]);
    assert_eq!(status.0, 0x0100_4004);
    assert_eq!(extents(status), [2047.0, 1.0, 2047.0, 1.0]);
}

#[test]
fn corners_are_grown_and_cut_points_are_not() {
    let near = [vertex(-0.5, -0.5, -0.5), vertex(0.5, -0.25, 0.5), vertex(-0.25, 0.5, 0.5)];
    let status = projected(UNDRAWN, &[&near]);
    assert_eq!(status.0, 0x0100_0010);
    assert_eq!(extents(status), [5.0, 13.0, 3.0, 11.0]);
}

#[test]
fn corners_outside_the_sides_count_and_stay_in_the_viewport() {
    let right = [vertex(-0.5, -0.5, 0.5), vertex(1.5, -0.25, 0.5), vertex(-0.25, 0.5, 0.5)];
    assert_eq!(extents(projected(UNDRAWN, &[&right])), [3.0, 16.0, 3.0, 13.0]);
}

#[test]
fn a_vertex_no_figure_uses_still_counts() {
    let triangle = [vertex(-0.5, -0.5, 0.5), vertex(0.5, -0.25, 0.5), vertex(-0.25, 0.5, 0.5)];
    let spare = [vertex(1.5, -0.75, 0.5)];
    let screen = Screen::early(&[0, 0, 16, 16, 0, 0]);
    let status = after_projected(UNDRAWN, (&[&triangle], &spare), (screen, WHOLE), true);
    assert_eq!(status.0, 0x0100_0002);
    assert_eq!(extents(status), [3.0, 16.0, 3.0, 15.0]);
}

/// 同じ三角形を重ねて描くと、範囲は一画素ずつ広がる (d3d6vb.golden の first と again)。
#[test]
fn drawing_again_grows_the_box_again() {
    let triangle = [vertex(-0.75, -0.75, 0.0), vertex(-0.75, 0.875, 0.5), vertex(0.875, 0.5, 1.0)];
    let once = projected(UNDRAWN, &[&triangle]);
    assert_eq!(extents(once), [1.0, 16.0, 0.0, 15.0]);
    assert_eq!(extents(projected(once, &[&triangle])), [0.0, 16.0, 0.0, 16.0]);
}

#[test]
fn stats_words_have_no_spans() {
    let counts = Counts { triangles: 1, lines: 2, points: 3, vertices: 4 };
    assert_eq!(counts.words(), [24, 1, 2, 3, 0, 4]);
}

fn any_point() -> impl Strategy<Value = [f32; 2]> {
    [-40.0f32..60.0, -40.0f32..60.0]
}

fn any_vertex() -> impl Strategy<Value = (f32, f32, f32)> {
    (-3.0f32..3.0, -3.0f32..3.0, -1.0f32..2.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_box_holds_every_placed_point(first in proptest::collection::vec(any_point(), 1..6), second in proptest::collection::vec(any_point(), 1..6)) {
        let once = after_screen(UNDRAWN, &first, WHOLE, Tracked { codes: true, extents: true });
        let twice = after_screen(once, &second, WHOLE, Tracked { codes: true, extents: true });
        let [left, right, top, bottom] = extents(twice);
        for [x, y] in first.iter().chain(&second) {
            prop_assert!(left <= *x && *x <= right && top <= *y && *y <= bottom);
        }
        // どれかが外の符号は減らず、どれも外の符号は増えない。
        prop_assert_eq!(twice.0 & once.0 & 0xfff, once.0 & 0xfff);
        prop_assert_eq!(twice.0 & INTERSECTION & !once.0, 0);
    }

    #[test]
    fn a_projected_box_stays_in_the_viewport(places in proptest::array::uniform3(any_vertex())) {
        let corners = places.map(|(x, y, z)| vertex(x, y, z));
        let status = projected(UNDRAWN, &[&corners]);
        let [left, right, top, bottom] = extents(status);
        if left <= right {
            prop_assert!(left >= 0.0 && right <= 16.0 && top >= 0.0 && bottom <= 16.0);
        }
        // 中の頂点の位置は箱に入る。
        for corner in &corners {
            if clip_codes(corner) == 0 {
                let [x, y] = [corner.x * 16.0, 16.0 - corner.y * 16.0];
                prop_assert!(left <= x && x <= right && top <= y && y <= bottom);
            }
        }
    }

    #[test]
    fn turning_both_off_changes_nothing(points in proptest::collection::vec(any_point(), 0..6)) {
        prop_assert_eq!(after_screen(UNDRAWN, &points, WHOLE, Tracked { codes: false, extents: false }), UNDRAWN);
    }

    /// 符号の無い点は箱の中。左右・上下・前後は、w が負でなければ同時に外にならない。
    #[test]
    fn no_code_means_inside(at in proptest::array::uniform3(prop_oneof![Just(0.0f32), Just(1.0), -2.0f32..3.0]), w in prop_oneof![Just(1.0f32), 0.0f32..2.0]) {
        let [x, y, z] = at;
        let codes = codes_of([x, y, z, w]);
        for (value, low, high) in [(x, LEFT, RIGHT), (y, BOTTOM, TOP), (z, FRONT, BACK)] {
            prop_assert_eq!(codes & low != 0, value < 0.0);
            prop_assert_eq!(codes & high != 0, value > w);
            prop_assert!(codes & low == 0 || codes & high == 0);
        }
        prop_assert_eq!(codes == 0, at.iter().all(|value| (0.0..=w).contains(value)));
    }
}

proptest::proptest! {
    #[test]
    fn a_viewport_holds_only_its_points(area in (0..1000u32, 0..1000u32, 0..1000u32, 0..1000u32), (x, y) in (0..2000u16, 0..2000u16)) {
        let (left, top, width, height) = area;
        let point = [f32::from(x).to_bits(), f32::from(y).to_bits()];
        let (x, y) = (u32::from(x), u32::from(y));
        let inside = x >= left && y >= top && x <= left.saturating_add(width) && y <= top.saturating_add(height);
        proptest::prop_assert_eq!(holds([left, top, width, height], &[point]), inside);
        proptest::prop_assert!(!holds([left, top, width, height], &[point, [f32::NAN.to_bits(); 2]]));
    }
}

proptest::proptest! {
    #[test]
    fn submitted_vertices_are_counted(before in proptest::prelude::any::<u32>(), more in proptest::prelude::any::<u32>()) {
        let mut counts = Counts { vertices: before, ..Counts::default() };
        counts.submit(more);
        proptest::prop_assert_eq!(counts, Counts { vertices: before.wrapping_add(more), ..Counts::default() });
    }
}
