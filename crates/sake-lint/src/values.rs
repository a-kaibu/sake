//! 台帳 (architecture.toml・exceptions.toml・invariants.toml) の値の読み方。

/// `["a", "b"]` の形の一行の配列を、空でない項目の列にする。
pub fn list(value: &str) -> Vec<String> {
    value
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|item| item.trim().trim_matches('"').to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}
