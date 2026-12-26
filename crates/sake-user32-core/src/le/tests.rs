//! little endian の読み取りの性質。

use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};

use super::{dword, word};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 中の位置は書いた値を読み、はみ出す位置は 0 を読む。
    #[test]
    fn words_read_little_endian_and_zero_outside(bytes in proptest::collection::vec(any::<u8>(), 0..16), at in 0usize..20) {
        let tail: Vec<u8> = bytes.iter().copied().skip(at).collect();
        let short = tail.first_chunk::<2>().map_or(0, |pair| u16::from_le_bytes(*pair));
        let long = tail.first_chunk::<4>().map_or(0, |quad| u32::from_le_bytes(*quad));
        prop_assert_eq!(word(&bytes, at), short);
        prop_assert_eq!(dword(&bytes, at), long);
    }
}
