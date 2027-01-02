//! 頂点の番号を、つなぎ方の図形ごとに組む。

/// つなぎ方で組む図形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assembly {
    /// 三角形。
    Triangles,
    /// 線。
    Lines,
    /// 点。
    Points,
}

/// つなぎ方 `topology` で、切れ目ごとの番号の列 `runs` を、図形ごとに並べた番号にする。
///
/// # 契約
/// - 拒む: 点・線の並びと帯・三角形の並びと帯 (1 から 5) でないつなぎ方なら `None`
/// - 後: 図形は列をまたがない。並びは足りない終わりを捨てる。帯の線は隣り合う二つ。三角形の帯の奇数番目は後の二つを入れ替え、数えは列ごとに始め直す @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11topology::the_default_host_matches_windows) @test(sake::guests d3d11restart::the_default_host_matches_windows) @test(assembled_shapes_have_whole_corners)
#[must_use]
pub fn assembled(topology: u32, runs: &[Vec<u32>]) -> Option<(Vec<u32>, Assembly)> {
    let assembly = match topology {
        1 => Assembly::Points,
        2 | 3 => Assembly::Lines,
        4 | 5 => Assembly::Triangles,
        _ => return None,
    };
    let mut made = Vec::new();
    for run in runs {
        match topology {
            2 => made.extend_from_slice(run.as_chunks::<2>().0.as_flattened()),
            3 => made.extend(run.windows(2).flatten()),
            4 => made.extend_from_slice(run.as_chunks::<3>().0.as_flattened()),
            5 => {
                let turned = |(at, corners): (usize, &[u32])| match *corners {
                    [a, b, c] if at.is_multiple_of(2) => [a, b, c],
                    [a, b, c] => [a, c, b],
                    _ => [0; 3],
                };
                made.extend(run.windows(3).enumerate().flat_map(turned));
            }
            _ => made.extend_from_slice(run),
        }
    }
    Some((made, assembly))
}

#[cfg(test)]
mod tests {
    use proptest::collection::vec;
    use proptest::prelude::{any, prop_assert_eq, proptest};

    use super::{Assembly, assembled};

    proptest! {
        /// 帯の三角形は続く三つの頂点から成り、並びの三角形は三つずつの頂点から成る。
        #[test]
        fn assembled_shapes_have_whole_corners(corners in vec(any::<u32>(), 0..20), other in vec(any::<u32>(), 0..8)) {
            let one = |topology| assembled(topology, core::slice::from_ref(&corners));
            let both = |topology| assembled(topology, &[corners.clone(), other.clone()]);
            let lists = corners[..corners.len().saturating_sub(corners.len() % 3)].to_vec();
            prop_assert_eq!(one(4), Some((lists, Assembly::Triangles)));
            prop_assert_eq!(one(1), Some((corners.clone(), Assembly::Points)));
            let pairs = corners[..corners.len().saturating_sub(corners.len() % 2)].to_vec();
            prop_assert_eq!(one(2), Some((pairs, Assembly::Lines)));
            let joined: Vec<u32> = corners.windows(2).flatten().copied().collect();
            prop_assert_eq!(one(3), Some((joined, Assembly::Lines)));
            // 区切った列は、それぞれを組んで続けたもの。
            for topology in 1..=5 {
                let (first, kind) = one(topology).expect("組めるつなぎ方");
                let (second, _) = assembled(topology, core::slice::from_ref(&other)).expect("組めるつなぎ方");
                prop_assert_eq!(both(topology), Some(([first, second].concat(), kind)));
            }
            let (strip, _) = one(5).expect("帯");
            prop_assert_eq!(strip.len(), corners.len().saturating_sub(2).saturating_mul(3));
            for (found, given) in strip.chunks(3).zip(corners.windows(3)) {
                let (mut found, mut given) = (found.to_vec(), given.to_vec());
                prop_assert_eq!(found[0], given[0]);
                found.sort_unstable();
                given.sort_unstable();
                prop_assert_eq!(found, given);
            }
        }
    }

    /// 上下に折れて進む帯の三角形は、全て同じ向きになる。
    #[test]
    fn a_strip_keeps_its_winding() {
        let (corners, _) = assembled(5, &[(0..12).collect()]).expect("帯");
        let point = |index: u32| (i64::from(index), i64::from(index & 1));
        for corner in corners.chunks(3) {
            let [a, b, c] = [corner[0], corner[1], corner[2]].map(point);
            let cross = |(x, y): (i64, i64), (z, w): (i64, i64)| x.saturating_mul(w).saturating_sub(y.saturating_mul(z));
            let less = |(x, y): (i64, i64), (z, w): (i64, i64)| (x.saturating_sub(z), y.saturating_sub(w));
            assert_eq!(cross(less(b, a), less(c, a)).signum(), -1, "{corner:?}");
        }
        assert_eq!([0, 6, 10, 11, 12, 13].map(|topology| assembled(topology, &[vec![0, 1, 2]])), [const { None }; 6]);
    }
}
