//! 既定の行列の表の形。値は guest/xaudioset.golden の levels の行を写したもの。

use sake_save::{read, write};

use super::{Matrix, bytes_of};
use crate::units::Channels;

/// `count` チャンネル。
fn channels(count: u32) -> Channels {
    Channels::new(count).unwrap()
}

/// どの組にも、受け手と送り手のチャンネルの数の積の欄があり、同じ数どうしはそのまま写す。
#[test]
fn default_matrices_fit_their_channels() {
    for from in 1..=8 {
        for to in 1..=8 {
            let matrix = Matrix::default_for(channels(from), channels(to)).unwrap();
            assert_eq!(matrix.gains().len(), usize::try_from(from * to).unwrap());
            assert!(matrix.gains().iter().all(|gain| (0.0..=1.0).contains(gain)));
            assert_eq!(read::<Matrix>(&write(&matrix)), Ok(matrix.clone()));
            let row = usize::try_from(from).unwrap();
            if from == to {
                assert!(matrix.gains().iter().enumerate().all(|(at, gain)| *gain == f32::from(u8::from(at / row == at % row))));
            }
        }
    }
    assert_eq!(Matrix::default_for(channels(9), channels(2)), None);
    assert_eq!(Matrix::default_for(channels(2), channels(9)), None);
}

/// 一つの送り手は、左右の両方へそのまま届く。左右から一つへは半分ずつ。
#[test]
fn mono_and_stereo_match_windows() {
    let gains = |from, to| Matrix::default_for(channels(from), channels(to)).unwrap().gains().to_vec();
    assert_eq!(gains(1, 2), [1.0, 1.0]);
    assert_eq!(gains(2, 1), [0.5, 0.5]);
    assert_eq!(gains(2, 2), [1.0, 0.0, 0.0, 1.0]);
}

/// 頼んだ行列は、欄の数が合うものだけを受ける。
#[test]
fn asked_matrices_must_fit() {
    assert!(Matrix::new(channels(2), channels(3), vec![0.5; 6]).is_some_and(|matrix| matrix.from() == channels(2) && matrix.to() == channels(3)));
    assert_eq!(Matrix::new(channels(2), channels(3), vec![0.5; 5]), None);
}

proptest::proptest! {
    /// 欄の数は、受け手のチャンネルごとに送り手のチャンネルを数えたもの。並べたバイトの数は実際に書いた長さ。
    #[test]
    fn cells_are_single_floats(from in 1u32..=64, to in 1u32..=64) {
        let cells = Matrix::cells(channels(from), channels(to));
        proptest::prop_assert_eq!(cells, (0..to).flat_map(|_| 0..from).count());
        proptest::prop_assert_eq!(bytes_of(cells), vec![0f32; cells].iter().flat_map(|gain| gain.to_le_bytes()).count());
    }
}
