//! 一覧の試験の道具。

use super::rows::Row;

/// 文字も値も状態も無い項目 `count` 個。
pub(super) fn rows(count: usize) -> Vec<Row> {
    (0..count).map(|_| Row { cells: Vec::new(), state: 0, param: 0 }).collect()
}
