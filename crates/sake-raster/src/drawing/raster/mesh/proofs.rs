//! 平面の元の選び方の Kani の証明。

/// 有限の位置のどの三つでも、選んだものより前の位置は無く、同じ位置なら先の番号を選ぶ。
#[kani::proof]
#[kani::unwind(4)]
fn d3d9_plane_bases() {
    let ranks: [[f32; 2]; 3] = kani::any();
    kani::assume(ranks.iter().flatten().all(|at| at.is_finite()));
    let first = super::least(ranks);
    let [x, y] = ranks[first];
    for (number, [other_x, other_y]) in ranks.into_iter().enumerate() {
        assert!(x < other_x || (x == other_x && y <= other_y));
        assert!(number >= first || x != other_x || y != other_y);
    }
}
