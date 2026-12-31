//! ole32 の状態と、COM のオブジェクトの作り方。関数は `sake-ole32`。

use sake_ole32_core::security::Security;
use sake_save::Save;

pub mod bstr;
pub use sake_ole32_core::cases;
pub use sake_ole32_core::classobj;
pub use sake_ole32_core::marshal;
pub mod coinit;
pub mod com;
pub use sake_ole32_core::dragdrop;
pub mod errinfo;
pub mod flow;
pub mod object;
mod place;
pub mod registry;
pub mod shared;


/// ole32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Ole32 {
    /// スレッドごとの COM の初期化の回数。
    pub co_init: coinit::Com,
    /// スレッドごとのエラーの情報。
    pub errors: sake_ole32_core::errinfo::Errors,
    /// HGLOBAL の上の流れ。
    pub streams: flow::Streams,
    /// 作ったタスクバーの一覧。
    pub taskbars: sake_ole32_core::taskbar::Lists,
    /// COM のオブジェクトの領域。
    pub com: com::Com,
    /// プロセスにただ一つの IMalloc (CoGetMalloc・SHGetMalloc が最初に作る)。
    pub malloc: Option<u32>,
    /// WMI のオブジェクト。
    pub wmi: sake_ole32_core::wmi::Wmi,
    /// ProgID を一度でも引いたか (最初の一度だけが最後のエラーを変える)。
    pub classes_opened: bool,
    /// 登録したクラスのオブジェクト。
    pub classes: classobj::Classes,
    /// CoInitializeSecurity の状態。
    pub security: Security,
    /// CLSIDFromProgID がクラスを返したことがあるか (最初の一度と次からで最後のエラーが違う)。
    pub prog_id_found: bool,
    /// CLSIDFromProgID がクラスを返さなかったことがあるか (同じく)。
    pub prog_id_missed: bool,
    /// ドラッグして落とす先の登録。
    pub drops: dragdrop::Endpoints,
    /// CoMarshalInterface の参照の控え。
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
