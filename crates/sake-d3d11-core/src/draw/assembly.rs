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

/// つなぎ方 `topology` で並ぶ頂点の番号 `listed` を、図形ごとに並べたものにする。
///
/// # 契約
/// - 拒む: 点・線の並びと帯・三角形の並びと帯 (1 から 5) でないつなぎ方と、番号のバッファから来る (`indexed`) 帯は `None`
/// - 後: 並びは足りない終わりを捨てる。帯の線は隣り合う二つ。三角形の帯の奇数番目は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11topology::the_default_host_matches_windows) @test(assembled_shapes_have_whole_corners)
#[must_use]
pub fn assembled(topology: u32, indexed: bool, mut listed: Vec<u32>) -> Option<(Vec<u32>, Assembly)> {
    match topology {
        1 => Some((listed, Assembly::Points)),
        2 => {
            listed.truncate(listed.as_chunks::<2>().0.as_flattened().len());
            Some((listed, Assembly::Lines))
        }
        3 if !indexed => Some((listed.windows(2).flatten().copied().collect(), Assembly::Lines)),
        4 => {
            listed.truncate(listed.as_chunks::<3>().0.as_flattened().len());
            Some((listed, Assembly::Triangles))
        }
        5 if !indexed => {
            let turned = |(at, corners): (usize, &[u32])| match *corners {
                [a, b, c] if at.is_multiple_of(2) => [a, b, c],
                [a, b, c] => [a, c, b],
                _ => [0; 3],
            };
            Some((listed.windows(3).enumerate().flat_map(turned).collect(), Assembly::Triangles))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use proptest::collection::vec;
    use proptest::prelude::{any, prop_assert_eq, proptest};

    use super::{Assembly, assembled};

    proptest! {
        /// 帯の三角形は続く三つの頂点から成り、並びの三角形は三つずつの頂点から成る。
        #[test]
        fn assembled_shapes_have_whole_corners(corners in vec(any::<u32>(), 0..20)) {
            let triangles = |topology, indexed| assembled(topology, indexed, corners.clone()).map(|(found, kind)| {
                assert_eq!(kind, Assembly::Triangles);
                found
            });
            let lists = triangles(4, true).expect("三角形の並び");
            prop_assert_eq!(&lists[..], &corners[..corners.len().saturating_sub(corners.len() % 3)]);
            prop_assert_eq!(triangles(4, false), Some(lists));
            prop_assert_eq!(assembled(1, true, corners.clone()), Some((corners.clone(), Assembly::Points)));
            let pairs = corners[..corners.len().saturating_sub(corners.len() % 2)].to_vec();
            prop_assert_eq!(assembled(2, true, corners.clone()), Some((pairs, Assembly::Lines)));
            let joined: Vec<u32> = corners.windows(2).flatten().copied().collect();
            prop_assert_eq!(assembled(3, false, corners.clone()), Some((joined, Assembly::Lines)));
            prop_assert_eq!(assembled(3, true, corners.clone()), None);
            let strip = triangles(5, false).expect("帯");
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
        let (corners, _) = assembled(5, false, (0..12).collect()).expect("帯");
        let point = |index: u32| (i64::from(index), i64::from(index & 1));
        for corner in corners.chunks(3) {
            let [a, b, c] = [corner[0], corner[1], corner[2]].map(point);
            let cross = |(x, y): (i64, i64), (z, w): (i64, i64)| x.saturating_mul(w).saturating_sub(y.saturating_mul(z));
            let less = |(x, y): (i64, i64), (z, w): (i64, i64)| (x.saturating_sub(z), y.saturating_sub(w));
            assert_eq!(cross(less(b, a), less(c, a)).signum(), -1, "{corner:?}");
        }
        assert_eq!(assembled(5, true, vec![0, 1, 2]), None);
        assert_eq!([0, 6, 10, 11, 12, 13].map(|topology| assembled(topology, false, vec![0, 1, 2])), [const { None }; 6]);
    }
}
