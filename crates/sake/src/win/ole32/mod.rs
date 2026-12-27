//! ole32 の状態と、COM のオブジェクトの作り方。関数は `sake-ole32`。

use sake_ole32_core::security::Security;
use sake_save::Save;

pub mod bstr;
pub use sake_ole32_core::cases;
pub use sake_ole32_core::classobj;
pub use sake_ole32_core::marshal;
pub mod coinit;
pub mod com;
pub mod dragdrop;
pub mod errinfo;
pub mod flow;
pub mod object;
mod place;
pub mod shared;
pub mod wmi;

#[cfg(kani)]
mod proofs;

/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    #[save(1)]
    pub co_init: coinit::Com,
    /// スレッドごとのエラーの情報。
    #[save(8)]
    pub errors: errinfo::Errors,
    /// HGLOBAL の上の流れ。
    #[save(2)]
    pub streams: flow::Streams,
    /// 作ったタスクバーの一覧。
    #[save(3)]
    pub taskbars: com::Counted<()>,
    /// COM のオブジェクトの領域。
    #[save(4)]
    pub com: com::Com,
    /// プロセスにただ一つの IMalloc (CoGetMalloc・SHGetMalloc が最初に作る)。
    #[save(5)]
    pub malloc: Option<u32>,
    /// WMI のオブジェクト。
    #[save(6)]
    pub wmi: wmi::Wmi,
    /// ProgID を一度でも引いたか (最初の一度だけが最後のエラーを変える)。
    #[save(7)]
    pub classes_opened: bool,
    /// 登録したクラスのオブジェクト。
    #[save(9, absent = classobj::Classes::default())]
    pub classes: classobj::Classes,
    /// CoInitializeSecurity の状態。
    #[save(10, absent = Security::default())]
    pub security: Security,
    /// CLSIDFromProgID がクラスを返したことがあるか (最初の一度と次からで最後のエラーが違う)。
    #[save(11, absent = false)]
    pub prog_id_found: bool,
    /// CLSIDFromProgID がクラスを返さなかったことがあるか (同じく)。
    #[save(12, absent = false)]
    pub prog_id_missed: bool,
    /// ドラッグして落とす先の登録。
    #[save(13, absent = dragdrop::Endpoints::default())]
    pub drops: dragdrop::Endpoints,
    /// CoMarshalInterface の参照の控え。
    #[save(14, absent = marshal::Marshals::default())]
    pub marshals: marshal::Marshals,
}

impl crate::win::Windows {
    /// 動いているプロセスの ole32 の状態 (見るだけ)。
    #[must_use]
    pub const fn ole32(&self) -> &Ole32 {
        &self.own.ole32
    }
}

/// 土台の持つ関数は無い。全て `sake-ole32` にある。
pub(in crate::win) static TABLES: &[&[crate::win::api::Api]] = &[];

impl crate::win::ctx::SetsLastError for Ole32 {}
