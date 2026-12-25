//! comdlg32 の関数。

use sake_save::Save;

pub mod cases;
pub(super) mod title;

/// comdlg32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Comdlg32 {
    /// 道筋を見る関数を呼んだことがあるか (初めの呼び出しだけが、空の道筋でも最後のエラーを 0 にする)。
    #[save(1)]
    begun: bool,
}

impl Comdlg32 {
    /// 道筋を見る関数を呼んだことにする。
    ///
    /// # 契約
    /// - 後: プロセスで初めてなら真。呼んだことになる @test(sake::guests titlefirst::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 真偽を写すだけ
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    const fn begin(&mut self) -> bool {
        !core::mem::replace(&mut self.begun, true)
    }
}

sake::win::leaf::leaf!(Comdlg32, Comdlg32);

/// この DLL の関数の表。src/comdlg32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &title::APIS,
];

impl sake::win::ctx::SetsLastError for Comdlg32 {}
