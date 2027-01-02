//! 変換の位置を、手で解ける行列の答えと比べる。

use proptest::prelude::*;

use super::{Camera, Placed};
use crate::fixed3d::vertex::View;

/// 単位の行列。
fn identity() -> [f32; 16] {
    std::array::from_fn(|at| if at % 5 == 0 { 1.0 } else { 0.0 })
}

const VIEW: View = View { x: 0, y: 0, width: 32, height: 16, near: 0.0, far: 1.0 };

proptest! {
    /// 単位の行列は、切り取りの空間の位置を視野の中央から半分の大きさずつに置く。
    #[test]
    fn identity_places_clip_space_in_the_view(x in -64i16..64, y in -64i16..64) {
        let [across, down] = [x, y].map(|at| f32::from(at) / 64.0);
        let placed = Camera::new([identity(); 3], VIEW).place([across, down, 0.5]);
        prop_assert_eq!(placed, Some(Placed { screen: [16.0 + across * 16.0, 8.0 - down * 8.0], rhw: 1.0 }));
    }
}

#[test]
fn depths_outside_the_planes_are_refused() {
    let camera = Camera::new([identity(); 3], VIEW);
    assert_eq!([-0.5, 1.5].map(|z| camera.place([0.0, 0.0, z])), [None, None]);
    let mut behind = identity();
    behind[15] = -1.0;
    assert_eq!(Camera::new([identity(), identity(), behind], VIEW).place([0.0, 0.0, 0.5]), None);
}
