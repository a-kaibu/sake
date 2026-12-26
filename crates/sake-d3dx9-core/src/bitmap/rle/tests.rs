use proptest::collection::vec;
use proptest::prelude::*;

use super::decode;

/// 一行を、奇数番目の行は一画素ずつの繰り返しで、他は絶対の並びで書いた流れ。
fn encoded(rows: &[Vec<u8>], four: bool) -> Vec<u8> {
    let mut stream = Vec::new();
    for (y, row) in rows.iter().rev().enumerate() {
        let count = u8::try_from(row.len()).unwrap_or(0);
        if y & 1 == 1 || count < 3 {
            for &index in row {
                stream.extend_from_slice(&[1, if four { index << 4 } else { index }]);
            }
        } else {
            let bytes: Vec<u8> = if four { row.chunks(2).map(|pair| pair.iter().zip([4, 0]).fold(0, |byte, (index, shift)| byte | (index << shift))).collect() } else { row.clone() };
            stream.extend_from_slice(&[0, count]);
            stream.extend_from_slice(&bytes);
            stream.resize(stream.len().saturating_add(bytes.len() & 1), 0);
        }
        stream.extend_from_slice(&[0, 0]);
    }
    stream.extend_from_slice(&[0, 1]);
    stream
}

proptest! {
    #![proptest_config(crate::samples::config())]

    /// 行ごとに書いた流れは、元の上からの並びに戻る。
    #[test]
    fn encoded_rows_decode_back((width, seed) in (1usize..20).prop_flat_map(|width| (Just(width), vec(vec(0u8..16, width), 1..6))), four in any::<bool>()) {
        let pixels: Vec<u8> = seed.iter().flatten().copied().collect();
        prop_assert_eq!(decode(&encoded(&seed, four), four, width, seed.len()), Some(pixels));
    }

    /// 一つでも書かない画素があれば読まない。画像の外に書く流れも読まない。
    #[test]
    fn skipped_pixels_are_refused(width in 2usize..20, height in 1usize..6, count in any::<u8>(), four in any::<bool>()) {
        let short = u8::try_from(width.saturating_sub(1)).unwrap_or(0);
        prop_assert_eq!(decode(&[short, 1, 0, 1], four, width, height), None);
        let long = u8::try_from(width.saturating_add(1)).unwrap_or(0).max(count.saturating_add(20));
        prop_assert_eq!(decode(&[long, 1, 0, 1], four, width, height), None);
    }
}
