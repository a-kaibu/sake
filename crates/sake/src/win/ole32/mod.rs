//! ole32 の関数と、その状態。

use sake_ole32_core::security::Security;
use sake_save::Save;

pub(super) mod activate;
pub mod cases;
pub(super) mod classobj;
mod clsid;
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
mod security;

#[cfg(kani)]
mod proofs;

/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    #[save(1)]
    pub(in crate::win) co_init: coinit::Com,
    /// スレッドごとのエラーの情報。
    #[save(8)]
    pub(in crate::win) errors: errinfo::Errors,
    /// HGLOBAL の上の流れ。
    #[save(2)]
    pub(in crate::win) streams: flow::Streams,
    /// 作ったタスクバーの一覧。
    #[save(3)]
    taskbars: taskbar::Lists,
    /// COM のオブジェクトの領域。
    #[save(4)]
    pub(in crate::win) com: com::Com,
    /// プロセスにただ一つの IMalloc (CoGetMalloc・SHGetMalloc が最初に作る)。
    #[save(5)]
    pub(in crate::win) malloc: Option<u32>,
    /// WMI のオブジェクト。
    #[save(6)]
    wmi: wmi::Wmi,
    /// ProgID を一度でも引いたか (最初の一度だけが最後のエラーを変える)。
    #[save(7)]
    classes_opened: bool,
    /// 登録したクラスのオブジェクト。
    #[save(9, absent = classobj::Classes::default())]
    pub(in crate::win) classes: classobj::Classes,
    /// CoInitializeSecurity の状態。
    #[save(10, absent = Security::default())]
    pub(in crate::win) security: Security,
    /// CLSIDFromProgID がクラスを返したことがあるか (最初の一度と次からで最後のエラーが違う)。
    #[save(11, absent = false)]
    prog_id_found: bool,
    /// CLSIDFromProgID がクラスを返さなかったことがあるか (同じく)。
    #[save(12, absent = false)]
    prog_id_missed: bool,
}

impl crate::win::Windows {
    /// 動いているプロセスの ole32 の状態 (見るだけ)。
    #[must_use]
    pub const fn ole32(&self) -> &Ole32 {
        &self.own.ole32
    }
}

/// この DLL の関数の表。win/ole32/ の下の `static APIS` を全て並べる。
pub(in crate::win) static TABLES: &[&[crate::win::api::Api]] = &[
    &activate::APIS,
    &classobj::APIS,
    &clsid::APIS,
    &coinit::APIS,
    &guidtext::APIS,
    &malloc::APIS,
    &errinfo::APIS,
    &propvariant::APIS,
    &security::APIS,
    &stream::APIS,
];

impl crate::win::ctx::SetsLastError for Ole32 {}
