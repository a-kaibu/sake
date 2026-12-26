//! 帯の続く三角形の、平面の元の選び方を確かめる。

use proptest::prelude::*;

use super::super::Corner;
use super::Mesh;
use crate::geom::{Rect, edge};
use crate::single::trunc_i32;

/// 描く範囲。
const CLIP: Rect<u32> = Rect { left: 0, top: 0, right: 800, bottom: 600 };

/// 画素の位置 `at` の頂点。
fn corner([x, y]: [i16; 2]) -> Corner {
    let snap = |at: i16| i64::from(at).saturating_mul(256);
    Corner { x: snap(x), y: snap(y), place: [x, y].map(f32::from), color: [0; 4], glow: [0; 4], uv: [0.0; 2] }
}

/// 帯 `places` の三角形の番号。
fn strip<T>(places: &[T]) -> impl Iterator<Item = [usize; 3]> {
    (0..places.len()).zip(1..).zip(2..places.len()).map(|((one, next), last)| [one, next, last])
}

/// 帯 `places` の三角形ごとの、平面の元の位置。面積が無ければ `None`。
fn bases(places: &[[i16; 2]]) -> Vec<Option<[f32; 2]>> {
    chosen(&places.iter().copied().map(corner).collect::<Vec<_>>())
}

/// 帯 `corners` の三角形ごとの、平面の元の位置。
fn chosen(corners: &[Corner]) -> Vec<Option<[f32; 2]>> {
    let mut mesh = Mesh::new(corners, CLIP).unwrap();
    strip(corners).map(|numbers| mesh.triangle(numbers, true).map(|triangle| triangle.corners()[0].place)).collect()
}

/// [`bases`] の、端数のある位置のもの。
fn near(places: &[[f32; 2]]) -> Vec<Option<[f32; 2]>> {
    let snap = |at: f32| i64::from(trunc_i32(at * 256.0));
    let corners: Vec<Corner> = places.iter().map(|place| Corner { x: snap(place[0]), y: snap(place[1]), place: *place, ..corner([0, 0]) }).collect();
    chosen(&corners)
}

/// 端を越えた三角形の頂点は、続く三角形では、画素の位置の頂点より左として選ばれる。左の端の外の頂点だけはそれより左にある。
#[test]
fn cut_corners_keep_their_clip_places() {
    // 切らない三角形は一番左の、同じなら一番上の頂点。
    assert_eq!(bases(&[[300, 200], [100, 300], [100, 100]]), [Some([100.0, 100.0])]);
    // 上の端で切った三角形の次は、新しい頂点が一番左でも選ばれない。その次の、切っていない三角形の次も同じ。
    assert_eq!(bases(&[[469, 108], [497, -33], [656, 196], [557, 126], [477, 156], [508, 76]]), [Some([469.0, 108.0]), Some([497.0, -33.0]), Some([557.0, 126.0]), Some([557.0, 126.0])]);
    // 新しい頂点が左の端の外なら、それが一番左。
    assert_eq!(bases(&[[300, 200], [500, -100], [400, 300], [-50, 100]]), [Some([300.0, 200.0]), Some([-50.0, 100.0])]);
    // 三頂点とも右の端の外なら何も描かず、その頂点の位置も替わらない。
    assert_eq!(bases(&[[900, 100], [950, 300], [850, 200], [500, 150]]), [Some([850.0, 200.0]), Some([500.0, 150.0])]);
    // 端の画素の中心と角の間の頂点は、切っても形が変わらないが、位置は替わる。
    assert_eq!(near(&[[200.0, 300.0], [100.0, -0.25], [300.0, 200.0], [50.0, 200.0]]), [Some([100.0, -0.25]), Some([100.0, -0.25])]);
    assert_eq!(near(&[[130.0, -5.0], [180.0, -0.25], [161.0, -13.0], [141.0, 34.0]]), [Some([130.0, -5.0]), Some([141.0, 34.0])]);
    // 切った二頂点の横が同じなら、上を正とする座標で比べるので、下の頂点。
    assert_eq!(bases(&[[700, 500], [100, 400], [100, 700], [90, 500]]), [Some([100.0, 400.0]), Some([100.0, 700.0])]);
    // 描く範囲が無ければ、描く三角形も無い。
    assert!(Mesh::new(&[], Rect { right: 0, ..CLIP }).is_none());
    // 頂点が足りないか、面積が無いか、裏を向く三角形は無い。
    let mut mesh = Mesh::new(&[[0, 0], [9, 0], [0, 9], [5, 0]].map(corner), CLIP).unwrap();
    assert!(mesh.triangle([0, 1, 4], true).is_none());
    assert!(mesh.triangle([0, 1, 3], true).is_none());
    assert!(mesh.triangle([0, 2, 1], false).is_none());
    assert!(mesh.triangle([0, 2, 1], true).is_some());
    assert!(mesh.triangle([0, 1, 2], false).is_some());
}

proptest! {
    /// 平面の元は、前に切った三角形の頂点を -1 から 1 の座標、他を画素の位置で比べた一番小さい頂点で、残りは同じ向きに続く。
    #[test]
    fn bases_are_the_least_kept_places(places in prop::collection::vec([-200i16..1000, -200i16..800], 3..9)) {
        let corners: Vec<Corner> = places.iter().copied().map(corner).collect();
        let mut mesh = Mesh::new(&corners, CLIP).unwrap();
        let mut moved = vec![false; places.len()];
        for numbers in strip(&places) {
            let least = numbers.into_iter().min_by(|one, other| {
                let rank = |number: usize| {
                    let [x, y] = places[number].map(f32::from);
                    if moved[number] { ((x + 0.5 - 400.0) * (1.0 / 400.0), -((y + 0.5 - 300.0) * (1.0 / 300.0))) } else { (x, y) }
                };
                rank(*one).partial_cmp(&rank(*other)).unwrap()
            }).unwrap();
            let outs = [|[x, _]: [i16; 2]| x < 0, |[x, _]: [i16; 2]| x > 800, |[_, y]: [i16; 2]| y < 0, |[_, y]: [i16; 2]| y > 600].map(|out| numbers.iter().filter(|number| out(places[**number])).count());
            if outs.iter().any(|count| *count > 0) && !outs.contains(&3) {
                for number in numbers {
                    moved[number] = true;
                }
            }
            let [a, b, c] = numbers.map(|number| [corners[number].x, corners[number].y]);
            let made = mesh.triangle(numbers, true);
            prop_assert_eq!(made.is_none(), edge(a.into(), b.into(), c.into()) == 0);
            if let Some(triangle) = made {
                let turned = triangle.corners().map(|corner| [corner.x, corner.y]);
                prop_assert_eq!(turned[0], [corners[least].x, corners[least].y]);
                prop_assert_eq!(edge(turned[0].into(), turned[1].into(), turned[2].into()), edge(a.into(), b.into(), c.into()));
            }
        }
    }
}
