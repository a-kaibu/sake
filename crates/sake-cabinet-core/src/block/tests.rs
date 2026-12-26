use proptest::prelude::*;
use zlib_rs::{Deflate, DeflateFlush};

use super::{Unpacker, checksum, expand, sum_matches};

/// 定義どおりの検査の数: 4 バイトずつの小さい端の値と、余り (上の位から順) の排他的論理和。
fn model(bytes: &[u8], seed: u32) -> u32 {
    let whole = bytes.len().wrapping_sub(bytes.len() % 4);
    let mut sum = seed;
    for (at, &byte) in bytes[..whole].iter().enumerate() {
        sum ^= u32::from(byte) << (at % 4).wrapping_mul(8);
    }
    let rest = &bytes[whole..];
    let mut tail = 0;
    for &byte in rest {
        tail = tail << 8 | u32::from(byte);
    }
    sum ^ tail
}

/// 生の DEFLATE。
fn packed(plain: &[u8], dictionary: &[u8]) -> Vec<u8> {
    let mut stream = Deflate::new(6, false, 15);
    stream.set_dictionary(dictionary).expect("辞書");
    let mut out = vec![0; plain.len().wrapping_add(1024)];
    stream.compress(plain, &mut out, DeflateFlush::Finish).expect("圧縮");
    let made = usize::try_from(stream.total_out()).expect("長さ");
    out.truncate(made);
    out
}

/// 辞書と同じ並びを含む中身。
fn text() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(prop_oneof![Just(b'a'), Just(b'b'), any::<u8>()], 0..600)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn checksum_matches_the_definition(bytes in proptest::collection::vec(any::<u8>(), 0..64), seed in any::<u32>()) {
        prop_assert_eq!(checksum(&bytes, seed), model(&bytes, seed));
    }

    /// 検査の数が 0 なら確かめず、他は cbData 以降と中身の値だけを受ける。
    #[test]
    fn sum_is_checked_unless_zero(covered in proptest::collection::vec(any::<u8>(), 4..8), data in proptest::collection::vec(any::<u8>(), 0..64), change in 1u32..) {
        let right = model(&covered, model(&data, 0));
        let header = |sum: u32| [sum.to_le_bytes().as_slice(), &covered].concat();
        prop_assert!(sum_matches(&header(0), &data));
        prop_assert!(sum_matches(&header(right), &data));
        let wrong = right ^ change;
        prop_assert_eq!(sum_matches(&header(wrong), &data), wrong == 0);
    }

    /// 出力の置き場の中身を辞書にして圧縮したブロックは、同じ中身に戻る。長さが違えば受けない。
    #[test]
    fn mszip_reads_the_window(before in text(), plain in text(), tail in proptest::collection::vec(any::<u8>(), 0..4)) {
        let mut window = vec![0; 0x8000];
        window[..before.len()].copy_from_slice(&before);
        let data = [b"CK".as_slice(), &packed(&plain, &window), &tail].concat();
        let size = u32::try_from(plain.len()).expect("長さ");
        prop_assert_eq!(expand(Unpacker::MsZip { window: &window }, &data, size), Some(plain.clone()));
        prop_assert_eq!(expand(Unpacker::MsZip { window: &window }, &data, size.wrapping_add(1)), None);
        if size > 0 {
            prop_assert_eq!(expand(Unpacker::MsZip { window: &window }, &data, size.wrapping_sub(1)), None);
        }
        prop_assert_eq!(expand(Unpacker::MsZip { window: &window }, &data[1..], size), None);
    }

    /// 無圧縮は同じ長さのときだけ写す。0x8000 を超える出力は無い。
    #[test]
    fn stored_copies_the_same_length(data in proptest::collection::vec(any::<u8>(), 0..64), other in 0u32..0x1_0000) {
        let size = u32::try_from(data.len()).expect("長さ");
        prop_assert_eq!(expand(Unpacker::Stored, &data, size), Some(data.clone()));
        if other != size {
            prop_assert_eq!(expand(Unpacker::Stored, &data, other), None);
        }
    }
}
