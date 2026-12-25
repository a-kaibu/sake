//! ole32 の関数と、その状態。

pub(super) mod activate;
pub mod cases;
pub(super) mod clsid;
pub mod coinit;
pub mod com;
pub mod malloc;
mod propvariant;
pub mod shared;
pub mod bstr;
pub mod errinfo;
pub mod object;
pub mod flow;
pub mod stream;
pub(super) mod taskbar;
pub mod guidtext;
mod needs;
pub mod wmi;

#[cfg(kani)]
mod proofs;

/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    pub(in crate::win) co_init: coinit::Com,
    /// スレッドごとのエラーの情報。
    pub(in crate::win) errors: errinfo::Errors,
    /// HGLOBAL の上の流れ。
    pub(in crate::win) streams: flow::Streams,
    /// 作ったタスクバーの一覧。
    taskbars: taskbar::Lists,
    /// COM のオブジェクトの領域。
    pub(in crate::win) com: com::Com,
    /// プロセスにただ一つの IMalloc (CoGetMalloc・SHGetMalloc が最初に作る)。
    pub(in crate::win) malloc: Option<u32>,
    /// WMI のオブジェクト。
    wmi: wmi::Wmi,
    /// ProgID を一度でも引いたか (最初の一度だけが最後のエラーを変える)。
    classes_opened: bool,
}

impl crate::win::Windows {
    /// 動いているプロセスの ole32 の状態 (見るだけ)。
    #[must_use]
    pub const fn ole32(&self) -> &Ole32 {
        &self.own.ole32
    }
}

/// この DLL の関数の表。win/ole32/ の下の `static APIS` を全て並べる。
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
