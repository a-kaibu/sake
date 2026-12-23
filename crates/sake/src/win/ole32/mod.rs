//! ole32 の関数と、その状態。

pub(super) mod activate;
pub mod cases;
pub(super) mod clsid;
pub(super) mod coinit;
pub mod com;
pub(in crate::win) mod malloc;
mod propvariant;
pub(in crate::win) mod shared;
pub(in crate::win) mod flow;
pub(super) mod stream;
pub(super) mod guidtext;
mod needs;
pub mod wmi;

#[cfg(kani)]
mod proofs;

/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    pub(in crate::win) co_init: coinit::Com,
    /// HGLOBAL の上の流れ。
    pub(in crate::win) streams: flow::Streams,
    /// COM のオブジェクトの領域。
    pub(in crate::win) com: com::Com,
    /// プロセスにただ一つの IMalloc (CoGetMalloc・SHGetMalloc が最初に作る)。
    pub(in crate::win) malloc: Option<u32>,
    /// WMI のオブジェクト。
    wmi: wmi::Wmi,
    /// ProgID を一度でも引いたか (最初の一度だけが最後のエラーを変える)。
    classes_opened: bool,
}

impl crate::win::ctx::DllState for Ole32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.ole32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.ole32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Ole32`] の [`crate::win::api::Dll::tables`])。win/ole32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 7] = [
    &activate::APIS,
    &clsid::APIS,
    &coinit::APIS,
    &guidtext::APIS,
    &malloc::APIS,
    &propvariant::APIS,
    &stream::APIS,
];

impl crate::win::ctx::SetsLastError for Ole32 {}
