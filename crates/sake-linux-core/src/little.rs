//! 試験で並びを読み戻すもの。

/// `bytes` の `at` からの `width` バイトの、下の桁が先の数。
pub(crate) fn read(bytes: &[u8], at: usize, width: usize) -> u64 {
    bytes.iter().skip(at).take(width).rev().fold(0, |number, &byte| (number << 8) | u64::from(byte))
}
