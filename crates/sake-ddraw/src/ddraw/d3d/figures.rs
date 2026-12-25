//! 頂点の列を、点・線分・三角形へ分ける。

/// 頂点の列のつなぎ方 (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Topology {
    Points,
    Lines,
    Path,
    Triangles,
    Strip,
    Fan,
}

impl Topology {
    /// D3DPRIMITIVETYPE の番号から。
    pub(super) const fn of(kind: u32) -> Option<Self> {
        match kind {
            1 => Some(Self::Points),
            2 => Some(Self::Lines),
            3 => Some(Self::Path),
            4 => Some(Self::Triangles),
            5 => Some(Self::Strip),
            6 => Some(Self::Fan),
            _ => None,
        }
    }
}

/// 一度の描画の頂点と索引。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reading {
    /// つなぎ方。
    pub topology: Topology,
    /// 渡された頂点の数。
    pub count: u32,
    /// 図形に使う頂点の数。索引があれば `count` と同じ。
    pub used: u32,
    /// 索引の番地と、図形に使う数。
    pub indices: Option<(u32, u32)>,
}

impl Reading {
    /// 種類 `kind`、頂点の数 `count`、索引 `indices` の描画。
    ///
    /// # 契約
    /// - 拒む: 種類が列挙の外か、索引つきの点なら `None` で、何も描かない (guest/d3d7place.golden の spots 01 02 01) @kani(ddraw_lists_read_whole_triangles)
    /// - 後: 索引があれば索引、無ければ頂点を、[`Reading::drawn`] だけ使う @kani(ddraw_lists_read_whole_triangles) @test(sake::guests d3d7place::the_default_host_matches_windows)
    pub(super) const fn of(kind: u32, count: u32, indices: Option<(u32, u32)>) -> Option<Self> {
        let Some(topology) = Topology::of(kind) else { return None };
        match (indices, topology) {
            (Some(_), Topology::Points) => None,
            (Some((at, picks)), Topology::Lines | Topology::Path | Topology::Triangles | Topology::Strip | Topology::Fan) => Some(Self { topology, count, used: count, indices: Some((at, Self::drawn(topology, picks))) }),
            (None, _) => Some(Self { topology, count, used: Self::drawn(topology, count), indices: None }),
        }
    }

    /// `count` を渡した描画が図形に使う頂点の数。
    ///
    /// # 契約
    /// - 後: 三角形の並びは (`count` + 1) / 3 個の三角形の頂点で、数が 3 で割って 2 余れば渡した数より一つ多い。ほかは `count` @kani(ddraw_lists_read_whole_triangles) @test(sake::guests d3d7place::the_default_host_matches_windows)
    const fn drawn(topology: Topology, count: u32) -> u32 {
        match topology {
            Topology::Triangles => (count.saturating_add(1) / 3).saturating_mul(3),
            Topology::Points | Topology::Lines | Topology::Path | Topology::Strip | Topology::Fan => count,
        }
    }
}

/// 描く図形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Figures<T> {
    pub points: Vec<T>,
    pub segments: Vec<[T; 2]>,
    pub triangles: Vec<[T; 3]>,
}

impl<T: Copy> Figures<T> {
    /// 一つも無い。
    pub(super) const fn none() -> Self {
        Self { points: Vec::new(), segments: Vec::new(), triangles: Vec::new() }
    }

    /// 頂点の列を分ける。半端な頂点は使わない。
    pub(super) fn of(topology: Topology, verts: &[T]) -> Self {
        let mut found = Self::none();
        match topology {
            Topology::Points => found.points.extend_from_slice(verts),
            Topology::Lines => found.segments.extend_from_slice(verts.as_chunks::<2>().0),
            Topology::Path => found.segments.extend(verts.array_windows::<2>()),
            Topology::Triangles => found.triangles.extend_from_slice(verts.as_chunks::<3>().0),
            Topology::Strip => {
                for (index, [first, second, third]) in verts.array_windows::<3>().enumerate() {
                    found.triangles.push(if index % 2 == 1 { [*first, *third, *second] } else { [*first, *second, *third] });
                }
            }
            Topology::Fan => {
                let Some((hub, rest)) = verts.split_first() else { return found };
                for [from, to] in rest.array_windows::<2>() {
                    found.triangles.push([*from, *to, *hub]);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topology_splits_its_vertices() {
        let verts = [0, 1, 2, 3, 4];
        let of = |kind: u32| Figures::of(Topology::of(kind).unwrap(), &verts);
        assert_eq!(of(1).points, verts);
        assert_eq!(of(2).segments, [[0, 1], [2, 3]]);
        assert_eq!(of(3).segments, [[0, 1], [1, 2], [2, 3], [3, 4]]);
        assert_eq!(of(4).triangles, [[0, 1, 2]]);
        assert_eq!(of(5).triangles, [[0, 1, 2], [1, 3, 2], [2, 3, 4]]);
        assert_eq!(of(6).triangles, [[1, 2, 0], [2, 3, 0], [3, 4, 0]]);
        for kind in [0, 7, u32::MAX] {
            assert_eq!(Topology::of(kind), None);
        }
        for kind in 1..=6 {
            for short in 0..=usize::from(kind > 1) + usize::from(kind > 3) {
                if kind > 1 {
                    assert_eq!(Figures::of(Topology::of(kind).unwrap(), &verts[..short]), Figures::none());
                }
            }
        }
    }
}
