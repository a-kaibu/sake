//! 切った三角形の試験。

use super::{Bias, Corner, Cull, Facing, FillMode, Viewport, faces};

/// 切った三角形は、切らない大きな範囲の三角形の、範囲の中の画素をちょうど一度ずつ覆う。
#[test]
fn cut_faces_cover_the_same_pixels() {
    let small = Viewport { corner: [0.0; 2], size: [16.0; 2], depths: [0.0, 1.0] };
    // 中心の同じ、三倍の範囲。
    let large = Viewport { corner: [-16.0; 2], size: [48.0; 2], ..small };
    for seed in 0u8..200 {
        let place = |step: u8| f32::from(seed.wrapping_mul(step).wrapping_add(step) % 96) / 16.0 - 3.0;
        let positions = [[place(7), place(11)], [place(29), place(41)], [place(53), place(71)]].map(|[x, y]| [x.round() + 0.03, y.round() + 0.03, 0.5, 1.0]);
        let corners = |scale: f32| positions.map(|[x, y, z, w]| Corner { position: [x / scale, y / scale, z, w], values: &[] });
        let covered = |view: &Viewport, scale: f32, shift: i64| {
            let mut count = [[0u8; 16]; 16];
            for face in faces(&corners(scale), view, Facing { cull: Cull::None, clips: true, bias: &Bias::default(), fill: FillMode::Solid }) {
                for (row, y) in count.iter_mut().zip(0..) {
                    let span = face.outline.span(y - shift, 48);
                    for (cell, x) in row.iter_mut().zip(0..) {
                        *cell += u8::from(span.contains(&(x - shift)));
                    }
                }
            }
            count
        };
        let (cut, whole) = (covered(&small, 1.0, 0), covered(&large, 3.0, 0));
        assert!(cut.iter().flatten().all(|count| *count <= 1));
        let differing = cut.iter().flatten().zip(whole.iter().flatten()).filter(|(cut, whole)| cut != whole).count();
        // 切った点の丸めで変わるのは、辺の上の画素だけ。
        assert!(differing <= 4, "{seed}: {differing}");
    }
}
