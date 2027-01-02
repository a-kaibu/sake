//! 実機の記録 (ゲストの golden) の語の並びを読む。

/// 記録の行 `name=個数 語,語,…` の語。
pub(super) fn words(line: &str) -> Vec<u32> {
    let lists = line.split(' ').nth(2).into_iter().flat_map(|list| list.split(','));
    lists.filter(|word| !word.is_empty()).map(|word| u32::from_str_radix(word.trim_start_matches("0x"), 16).unwrap()).collect()
}
