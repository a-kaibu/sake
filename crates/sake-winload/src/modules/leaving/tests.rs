//! 外す順を、根から着くかを一段ずつ広げて決めた答えと比べる。

use proptest::prelude::*;

use super::{Edge, detach_order};

/// 任意の import の並び (番号の外の import と、自分への import も混ぜる)。
pub(in crate::modules) fn any_edges(most: usize) -> impl Strategy<Value = Vec<Edge>> {
    proptest::collection::vec((proptest::bool::weighted(0.2), proptest::collection::vec(0..most, 0..4)).prop_map(|(root, targets)| Edge { root, targets }), 1..most)
}

/// 変わらなくなるまで一段ずつ広げた、根から着く番号。
fn spread(edges: &[Edge]) -> Vec<bool> {
    let mut seen: Vec<bool> = edges.iter().map(|edge| edge.root).collect();
    for _ in edges {
        seen = (0..edges.len()).map(|at| seen[at] || edges.iter().zip(&seen).any(|(edge, seen)| *seen && edge.targets.contains(&at))).collect();
    }
    seen
}

proptest! {
    /// 外す順は、根から着かない DLL を一度ずつ、import する DLL の後に並べる。断るのは、`first` から全てを順に外せない時だけ。
    #[test]
    fn modules_leave_once_after_their_importers(edges in any_edges(8), pick: prop::sample::Index) {
        let first = pick.index(edges.len());
        let kept = spread(&edges);
        let dying: Vec<usize> = (0..edges.len()).filter(|at| !kept[*at]).collect();
        // 外れた DLL だけに import される DLL を、`first` から一つずつ外していけるだけ外す。
        let mut gone = Vec::new();
        for _ in &edges {
            gone = (0..edges.len()).filter(|at| {
                let imported = (0..edges.len()).any(|from| edges[from].targets.contains(at) && !gone.contains(&from));
                !kept[*at] && !imported && (*at == first || gone.iter().any(|from: &usize| edges[*from].targets.contains(at)))
            }).collect();
        }
        match detach_order(&edges, first) {
            Some(order) if kept[first] => prop_assert!(order.is_empty()),
            None => prop_assert!(!kept[first] && gone != dying),
            Some(order) => {
                prop_assert_eq!(order.first(), Some(&first));
                let mut sorted = order.clone();
                sorted.sort_unstable();
                prop_assert_eq!(&sorted, &dying);
                for (at, index) in order.iter().enumerate() {
                    prop_assert!((0..edges.len()).filter(|from| edges[*from].targets.contains(index)).all(|from| order[..at].contains(&from)));
                }
            }
        }
    }
}

/// 実機で測った形の順。
#[test]
fn the_measured_orders_are_kept() {
    let order = |edges: &[(bool, &[usize])], first| {
        let edges: Vec<Edge> = edges.iter().map(|(root, targets)| Edge { root: *root, targets: targets.to_vec() }).collect();
        detach_order(&edges, first)
    };
    // guest/loadplug.c の four: 0 plugbase、1 plugtop (0)、2 plugside、3 plugwide (1, 2)。
    assert_eq!(order(&[(false, &[]), (false, &[0]), (false, &[]), (false, &[1, 2])], 3), Some(vec![3, 1, 0, 2]));
    // 0 が 2 と 1 を、1 が 2 を import する: 2 は、import する 0 と 1 の後に一度だけ。
    assert_eq!(order(&[(false, &[2, 1]), (false, &[2]), (false, &[])], 0), Some(vec![0, 1, 2]));
    // 根が import する DLL は残る。
    assert_eq!(order(&[(true, &[2]), (false, &[2]), (false, &[])], 1), Some(vec![1]));
    // 互いに import し合う DLL。
    assert_eq!(order(&[(false, &[1]), (false, &[0])], 0), None);
}
