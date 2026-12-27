//! 頂点の列を、点・線分・三角形へ分ける。

/// 頂点の列のつなぎ方 (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topology {
    /// D3DPT_POINTLIST。
    Points,
    /// D3DPT_LINELIST。
    Lines,
    /// D3DPT_LINESTRIP。
    Path,
    /// D3DPT_TRIANGLELIST。
    Triangles,
    /// D3DPT_TRIANGLESTRIP。
    Strip,
    /// D3DPT_TRIANGLEFAN。
    Fan,
}

impl Topology {
    /// D3DPRIMITIVETYPE の番号から。
    #[must_use]
    pub const fn of(kind: u32) -> Option<Self> {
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

/// 描画の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 図形の種類 (D3DPRIMITIVETYPE)。
    pub kind: u32,
    /// 頂点の数。
    pub count: u32,
}

/// 一度の描画の頂点と索引。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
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
    /// `asked` の、索引 `indices` の描画。
    ///
    /// # 契約
    /// - 拒む: 種類が列挙の外か、索引つきの点なら `None` で、何も描かない (guest/d3d7place.golden の spots 01 02 01) @kani(ddraw_lists_read_whole_triangles)
    /// - 後: 索引があれば索引、無ければ頂点を、[`Reading::drawn`] だけ使う @kani(ddraw_lists_read_whole_triangles) @test(sake::guests d3d7place::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(Asked { kind, count }: Asked, indices: Option<(u32, u32)>) -> Option<Self> {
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
    #[must_use]
    pub const fn drawn(topology: Topology, count: u32) -> u32 {
        match topology {
            Topology::Triangles => (count.saturating_add(1) / 3).saturating_mul(3),
            Topology::Points | Topology::Lines | Topology::Path | Topology::Strip | Topology::Fan => count,
        }
    }
}

/// 描く図形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figures<T> {
    /// 点。
    pub points: Vec<T>,
    /// 線分。
    pub segments: Vec<[T; 2]>,
    /// 三角形。
    pub triangles: Vec<[T; 3]>,
}

impl<T: Copy> Figures<T> {
    /// 一つも無い。
    #[must_use]
    pub const fn none() -> Self {
        Self { points: Vec::new(), segments: Vec::new(), triangles: Vec::new() }
    }

    /// 頂点の列を分ける。半端な頂点は使わない。
    #[must_use]
    pub fn of(topology: Topology, verts: &[T]) -> Self {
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
mod tests;
