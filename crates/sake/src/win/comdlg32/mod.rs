//! comdlg32 の関数。

pub mod cases;
pub(super) mod title;

/// comdlg32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Comdlg32 {
    /// 道筋を見る関数を呼んだことがあるか (初めの呼び出しだけが、空の道筋でも最後のエラーを 0 にする)。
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

impl crate::win::ctx::DllState for Comdlg32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.comdlg32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.comdlg32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Comdlg32`] の [`crate::win::api::Dll::tables`])。win/comdlg32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &title::APIS,
];

impl crate::win::ctx::SetsLastError for Comdlg32 {}
