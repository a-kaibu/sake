//! DXGI: dxgi.dll の `CreateDXGIFactory`・`CreateDXGIFactory1` と、工場・アダプタ・出力・画面へ出す鎖の方法。
//!
//! Direct3D 11 の装置と資源は DXGI のインターフェイス (IDXGIDevice・IDXGIResource・IDXGISurface) も持ち、画面へ出す鎖は
//! Direct3D 11 の資源を持つ。どちらの DLL のオブジェクトも一つの表 ([`object`]) に置き、`win/d3d11/` の処理の関数もこの状態を使う。

use sake_user32::desk::Desk;
use sake_d3d11_core::sharing::{Handles, Mutex};
use sake_d3d11_core::lives::Objects;
use sake_save::Save;
use kome::{ObjectId, ThreadId};
use sake_d3d11_core::lives::Id;
use sake_ordered::BTreeMap;

mod adapter;
pub mod cases;
mod factory;
pub(crate) mod iid;
pub(crate) mod needs;
pub(crate) mod object;
pub(crate) mod private;
mod modes;
#[cfg(kani)]
mod proofs;
pub(crate) mod status;
pub(crate) mod swap;
mod work;
pub mod vtables;

/// dxgi.dll と d3d11.dll の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Dxgi {
    /// オブジェクトと、ゲストに見せたポインタの表。
    #[save(1)]
    objects: Objects<object::Kind>,
    /// 消えたオブジェクトに付いていた、まだ手放していないゲストのオブジェクト。
    #[save(2)]
    farewells: Vec<u32>,
    /// 順に入れ替える出し方の鎖を作ったことがあるか。
    #[save(3, absent = false)]
    pub(crate) flipped: bool,
    /// ID3D10Multithread::Enter で止めているスレッドの、装置と起こす合図。
    #[save(4, absent = BTreeMap::new())]
    pub(crate) entering: BTreeMap<ThreadId, Entering>,
    /// この呼び出しで状態を書いた、状態を残さない文脈。呼び出しの終わりに状態を捨てる。
    #[save(5, absent = None)]
    pub(crate) discarded: Option<Id>,
    /// GetSharedHandle で渡したハンドルと、資源の番号。
    #[save(6, absent = Handles::default())]
    pub(crate) shared: Handles<Id>,
    /// 錠付きの共有の資源の番号と、その錠。
    #[save(7, absent = BTreeMap::new())]
    pub(crate) mutexes: BTreeMap<Id, Mutex<Id, ThreadId>>,
    /// IDXGIKeyedMutex::AcquireSync で止めているスレッド。
    #[save(8, absent = BTreeMap::new())]
    pub(crate) acquiring: BTreeMap<ThreadId, Acquiring>,
}

/// 共有の資源の錠を待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Acquiring {
    /// 待っている錠の資源。
    #[save(1)]
    pub(crate) resource: Id,
    /// 錠を渡されると立つ合図。
    #[save(2)]
    pub(crate) wake: ObjectId,
}

/// 装置の錠を待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Entering {
    /// 待っている錠の装置。
    #[save(1)]
    pub(crate) device: Id,
    /// 錠を渡されると立つ合図。
    #[save(2)]
    pub(crate) wake: ObjectId,
}

pub(crate) use self::adapter::SOFTWARE as SOFTWARE_ADAPTER;

/// S_FALSE。
pub(crate) const S_FALSE: u32 = 1;
/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
pub(crate) const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_FAIL。
pub(crate) const E_FAIL: u32 = 0x8000_4005;
/// DXGI_ERROR_INVALID_CALL。
pub(crate) const INVALID_CALL: u32 = 0x887A_0001;
/// DXGI_ERROR_NOT_FOUND。
pub(crate) const NOT_FOUND: u32 = 0x887A_0002;
/// DXGI_ERROR_UNSUPPORTED。
pub(crate) const UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_SDK_COMPONENT_MISSING。
pub(crate) const SDK_COMPONENT_MISSING: u32 = 0x887A_002D;
/// DXGI_ERROR_MORE_DATA。
const MORE_DATA: u32 = 0x887A_0003;

sake::win::leaf::leaf!(Dxgi, Dxgi, over Desk, settles private::settle, interfaces &vtables::INTERFACES, hooks crate::d3d11::multithread::HOOKS);

/// この DLL の関数の表。win/dxgi/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &factory::APIS,
];

impl sake::win::ctx::SetsLastError for Dxgi {}
