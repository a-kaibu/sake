//! 計測の記録 ([`sake_meter::profile::Profile`]) の読み方。`sake prof` と体験版の道具が使う。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`report`] | 枠の名前ごとの表 (top)、畳んだ連なり (folded)、二つの記録の比較 (diff) |
//! | [`flame`] | フレームグラフの HTML |
//! | [`triage`] | AI が次の一手を決めるための少ない語数の JSON (止まった所・次に実装する API・遅い所) |
//! | [`summary`] | 機械で読む要約 (終わり方と数) と、二つの記録の数の比較 |
//! | [`page`] | 一目で読む HTML のレポート (時系列・止まった所・実装していない import・熱いブロック) |

pub mod flame;
pub mod page;
pub mod report;
pub mod summary;
pub mod triage;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_page;
