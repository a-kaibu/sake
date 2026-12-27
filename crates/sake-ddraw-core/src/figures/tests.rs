use proptest::prelude::*;

use super::{Asked, Figures, Reading, Topology};

/// 頂点の番号の列を、一つずつ数えて分ける。
fn counted(kind: u32, verts: &[u32]) -> Figures<u32> {
    let at = |i: usize, ahead: usize| i.checked_add(ahead).and_then(|j| verts.get(j)).copied();
    let pair = |i| at(i, 0).zip(at(i, 1)).map(|(a, b)| [a, b]);
    let three = |i| at(i, 0).zip(at(i, 1)).zip(at(i, 2)).map(|((a, b), c)| [a, b, c]);
    let mut found = Figures::none();
    for i in 0..verts.len() {
        match kind {
            1 => found.points.extend(at(i, 0)),
            2 if i.is_multiple_of(2) => found.segments.extend(pair(i)),
            3 => found.segments.extend(pair(i)),
            4 if i.is_multiple_of(3) => found.triangles.extend(three(i)),
            5 => found.triangles.extend(three(i).map(|[a, b, c]| if i.is_multiple_of(2) { [a, b, c] } else { [a, c, b] })),
            6 if i > 0 => found.triangles.extend(pair(i).zip(at(0, 0)).map(|([a, b], hub)| [a, b, hub])),
            _ => {}
        }
    }
    found
}

#[test]
fn every_topology_splits_its_vertices() {
    let verts = [0, 1, 2, 3, 4];
    let of = |kind: u32| Topology::of(kind).map(|topology| Figures::of(topology, &verts));
    assert_eq!(of(4).map(|figures| figures.triangles), Some(vec![[0, 1, 2]]));
    assert_eq!(of(5).map(|figures| figures.triangles), Some(vec![[0, 1, 2], [1, 3, 2], [2, 3, 4]]));
    assert_eq!(of(6).map(|figures| figures.triangles), Some(vec![[1, 2, 0], [2, 3, 0], [3, 4, 0]]));
    for kind in [0, 7, u32::MAX] {
        assert_eq!(Topology::of(kind), None);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn figures_match_counting_one_vertex_at_a_time(kind in 1u32..=6, count in 0u32..40) {
        let verts: Vec<u32> = (0..count).collect();
        let found = Topology::of(kind).map(|topology| Figures::of(topology, &verts));
        prop_assert_eq!(found, Some(counted(kind, &verts)));
    }

    /// 索引の無い描画は渡した数を使う (三角形の並びは 3 の倍数へ丸める)。索引つきなら索引の数のほうを使う。
    #[test]
    fn a_reading_uses_whole_figures(kind in 0u32..8, count in 0u32..100, picks in proptest::option::of(0u32..100)) {
        let indices = picks.map(|picks| (16, picks));
        match Reading::of(Asked { kind, count }, indices) {
            None => prop_assert!(!(1..=6).contains(&kind) || (kind == 1 && picks.is_some())),
            Some(reading) => {
                let drawn = |given: u32| if kind == 4 { (given.saturating_add(1) / 3).saturating_mul(3) } else { given };
                prop_assert_eq!(reading.used, if picks.is_some() { count } else { drawn(count) });
                prop_assert_eq!(reading.indices, picks.map(|picks| (16, drawn(picks))));
            }
        }
    }
}
