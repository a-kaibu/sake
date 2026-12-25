//! 錠の範囲の性質。バッファの番地を 1 バイトずつ数えたものと比べる。

use proptest::prelude::*;

use super::split;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 二つの部分を並べると、`offset` から折り返して `bytes` 個の番地になる。
    #[test]
    fn parts_cover_the_range_around_the_end(size in 0..200u32, offset in 0..250u32, bytes in 0..250u32) {
        let found = split(size, offset, bytes);
        if size == 0 || offset >= size || bytes == 0 || bytes > size {
            prop_assert_eq!(found, None);
            return Ok(());
        }
        let (first, second) = found.ok_or_else(|| TestCaseError::fail("範囲を拒んだ"))?;
        let asked: Vec<u32> = (offset..offset.saturating_add(bytes)).map(|at| at.checked_rem(size).unwrap_or(0)).collect();
        let given: Vec<u32> = (offset..offset.saturating_add(first)).chain(0..second).collect();
        prop_assert_eq!(given, asked);
    }
}
