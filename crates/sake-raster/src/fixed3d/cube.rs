//! 立方体のテクスチャの面の選びと、面の中の座標 (D3D8.CUBE.FACE)。
//!
//! 向きの絶対値が一番大きい軸の面を読む。等しければ x、y、z の順に選ぶ。面の中は面ごとの端で止め (D3D8.CUBE.EDGE)、隣の面は混ぜない。

use sake_num::{Absent, OrAbsent as _};

/// 面の数。並びは D3DCUBEMAP_FACES の順 (+x, -x, +y, -y, +z, -z)。
pub const FACES: usize = 6;

/// 向き `direction` の読む面の番号。
///
/// # 契約
/// - 後: 絶対値が一番大きい軸の、符号の向きの面 @test(fixed3d::cube::tests::the_longest_axis_picks_the_face)
pub(super) fn face([x, y, z]: [f32; 3]) -> usize {
    if x.abs() >= y.abs() && x.abs() >= z.abs() {
        usize::from(x < 0.0)
    } else if y.abs() >= z.abs() {
        if y < 0.0 { 3 } else { 2 }
    } else if z < 0.0 {
        5
    } else {
        4
    }
}

/// 面 `face` の横・縦・軸の向きの値。軸の値は面の向きで正になる。
fn parts(face: usize, [x, y, z]: [f32; 3]) -> [f32; 3] {
    match face {
        0 => [-z, -y, x],
        1 => [z, -y, -x],
        2 => [x, z, y],
        3 => [x, -z, -y],
        4 => [x, -y, z],
        _ => [-x, -y, -z],
    }
}

/// 面 `face` の平面に向き `direction` を写した、面の中の座標 (1 が一辺)。
///
/// # 契約
/// - 後: 面の軸の値で割った二つの値を 0 から 1 に写す。面の軸の値が 0 なら (0, 0) @test(fixed3d::cube::tests::the_longest_axis_picks_the_face)
pub(super) fn on_face(face: usize, direction: [f32; 3]) -> [f64; 2] {
    let [across, down, along] = parts(face, direction);
    if along == 0.0 {
        return [0.0; 2];
    }
    let half = 0.5 / along;
    [across, down].map(|value| f64::from(value * half + 0.5))
}

/// 向き `here` の画素の、面の中の座標の、隣の画素への変化。`from` と `to` は足跡を量る二つの画素の向き。
///
/// # 契約
/// - 後: 向きの差を、`here` の面の値で商の微分にかけた値 (D3D8.CUBE.LOD) @test(sake::guests d3d8cube::the_default_host_matches_windows)
pub(super) fn slope(face: usize, here: [f32; 3], [from, to]: [[f32; 3]; 2]) -> [f32; 2] {
    let [across, down, along] = parts(face, here);
    if along == 0.0 {
        return [0.0; 2];
    }
    let [a, b, c] = parts(face, from);
    let [d, e, f] = parts(face, to);
    let change = |value: f32, step: f32| (step - value / along * (f - c)) / along * 0.5;
    [change(across, d - a), change(down, e - b)]
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn the_longest_axis_picks_the_face(direction in [-4.0f32..4.0, -4.0f32..4.0, -4.0f32..4.0]) {
            let face = super::face(direction);
            let [x, y, z] = direction;
            let longest = x.abs().max(y.abs()).max(z.abs());
            let along = direction.get(face / 2).map(|value| value.abs());
            prop_assert_eq!(along, Some(longest));
            let [u, v] = super::on_face(face, direction);
            prop_assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
        }
    }
}
