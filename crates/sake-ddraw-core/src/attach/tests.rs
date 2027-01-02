//! つなぎと付け方の性質。比べる相手は、新しい順の素朴な列。

use proptest::prelude::*;
use proptest::sample::select;

use super::*;

fn roles() -> impl Strategy<Value = Role> {
    select(vec![Role::Ring, Role::Depth, Role::Apart])
}

/// 二つの面の種類と、同じか違う大きさ。
fn shapes() -> impl Strategy<Value = Shape> {
    (any::<bool>(), any::<bool>(), select(vec![(1u32, 1u32), (2, 1), (1, 2)])).prop_map(|(texture, depth, (width, height))| Shape { texture, depth, size: sake_raster::geom::Size { width, height } })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn links_behave_as_a_stack_of_distinct_faces(ops in proptest::collection::vec((0u32..6, any::<bool>(), roles(), any::<bool>()), 0..20), asked in roles()) {
        let mut links = Links::new();
        let mut model: Vec<Link> = Vec::new();
        for (to, counted, role, join) in ops {
            if join {
                let link = Link { to, counted, role };
                links.join(link);
                model.insert(0, link);
            } else {
                links.part(to);
                model.retain(|link| link.to != to);
            }
        }
        prop_assert_eq!(links.all(), model.as_slice());
        prop_assert_eq!(links.latest(asked), model.iter().copied().find(|link| link.role == asked));
        let counted: Vec<u32> = model.iter().filter(|link| link.counted).map(|link| link.to).collect();
        prop_assert_eq!(links.into_counted(), counted);
    }

    #[test]
    fn shapes_decide_the_link(onto in shapes(), held in shapes(), seventh: bool) {
        let same_kind = (onto.texture, onto.depth) == (held.texture, held.depth);
        let expected = match (same_kind, held.depth) {
            (true, _) => Role::Ring,
            (false, true) => Role::Depth,
            (false, false) => Role::Apart,
        };
        prop_assert_eq!(onto.role(held), expected);
        let version = if seventh { SurfaceVersion::Seventh } else { SurfaceVersion::Fourth };
        let sizes_fit = onto.size == held.size || onto.texture != held.texture;
        prop_assert_eq!(onto.takes(held, version), sizes_fit && (!seventh || onto.depth != held.depth));
    }
}
