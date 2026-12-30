//! comdlg32 の関数。

use sake_save::Save;

pub(super) mod title;

/// comdlg32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Comdlg32 {
    /// 道筋を見る関数の呼び出しの記録。
    titles: sake_comdlg32_core::calls::Begun,
}

sake::win::leaf::leaf!(Comdlg32, Comdlg32);

/// この DLL の関数の表。src/comdlg32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &title::APIS,
];

impl sake::win::ctx::SetsLastError for Comdlg32 {}
