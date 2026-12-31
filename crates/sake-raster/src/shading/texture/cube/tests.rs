//! 立方体の面の選び方と、面の境のテクセルの性質。

use proptest::prelude::*;

use super::{Face, across_edge};

const FACES: [Face; 6] = [Face::Right, Face::Left, Face::Up, Face::Down, Face::Front, Face::Back];

proptest! {
    /// 向きの当たる面は、法線の成分がその大きさの最大で正。座標は 0 から 1 に収まる。
    #[test]
    fn faces_and_their_coordinates_agree(x in -8i16..8, y in -8i16..8, z in -8i16..8) {
        let toward = [x, y, z].map(f32::from);
        prop_assume!(toward.iter().any(|part| *part != 0.0));
        let face = Face::of(toward);
        let [_, _, out] = face.turned(toward);
        let most = toward.iter().fold(0.0f32, |most, part| most.max(part.abs()));
        prop_assert_eq!(out, most);
        prop_assert_eq!(FACES.get(face.index()), Some(&face));
        for part in face.project(toward) {
            prop_assert!((0.0..=1.0).contains(&part));
        }
        // 面の上の点は、その面の座標に戻る。
        let turned = face.turned(toward);
        prop_assert_eq!(turned.iter().map(|part| part.abs()).fold(0.0f32, f32::max), most);
    }

    /// 面の外に一つ出たテクセルは、隣の面の中で、そこから一つ戻るともとの面の縁に接する。
    #[test]
    fn crossed_texels_stay_inside(face in 0usize..6, edge in 1i32..9, along in 0i32..9, side in 0usize..4) {
        let along = along.rem_euclid(edge);
        let face = FACES[face];
        let (column, row) = match side {
            0 => (-1, along),
            1 => (edge, along),
            2 => (along, -1),
            _ => (along, edge),
        };
        let (next, to_column, to_row) = across_edge(face, column, row, edge);
        prop_assert_ne!(next, face);
        prop_assert!((0..edge).contains(&to_column) && (0..edge).contains(&to_row));
        // 隣の面の縁のテクセルなので、座標の少なくとも一つは端。
        prop_assert!(to_column == 0 || to_column == edge.saturating_sub(1) || to_row == 0 || to_row == edge.saturating_sub(1));
    }
}
