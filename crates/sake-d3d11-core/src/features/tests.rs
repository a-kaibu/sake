//! 答えの大きさ。

use super::answer;

/// 番号ごとに受ける大きさは一つで、14 番だけは一語長い大きさも受ける。
#[test]
fn each_feature_takes_its_own_size() {
    // D3D11_FEATURE の番号順の、構造体のバイト数。
    let sizes = [8, 4, 8, 8, 4, 56, 4, 4, 8, 4, 16, 4, 4, 16, 32, 4, 8, 4, 4, 4, 8];
    for (feature, expected) in (0u32..).zip(sizes) {
        let taken: Vec<u32> = (0..80).filter(|size| answer(feature, *size).is_some()).collect();
        assert_eq!(taken, if feature == 14 { vec![32, 36] } else { vec![expected] }, "{feature} 番");
        assert_eq!(answer(feature, expected).map(|(words, longer)| (words.len(), longer)), usize::try_from(expected >> 2).ok().map(|words| (words, false)));
    }
    assert_eq!(answer(14, 36).map(|(_, longer)| longer), Some(true));
    assert_eq!([answer(21, 4), answer(u32::MAX, 4)], [None, None]);
}
