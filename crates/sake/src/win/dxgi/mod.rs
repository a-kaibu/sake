//! DXGI: dxgi.dll の `CreateDXGIFactory`・`CreateDXGIFactory1` と、工場・アダプタ・出力・画面へ出す鎖の方法。
//!
//! Direct3D 11 の装置と資源は DXGI のインターフェイス (IDXGIDevice・IDXGIResource・IDXGISurface) も持ち、画面へ出す鎖は
//! Direct3D 11 の資源を持つ。どちらの DLL のオブジェクトも一つの表 ([`object`]) に置き、`win/d3d11/` の処理の関数もこの状態を使う。

mod adapter;
pub mod cases;
mod factory;
pub(in crate::win) mod iid;
pub(in crate::win) mod needs;
pub(in crate::win) mod object;
pub(in crate::win) mod private;
mod modes;
#[cfg(kani)]
mod proofs;
mod swap;
pub mod vtables;

/// dxgi.dll と d3d11.dll の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Dxgi {
    /// オブジェクトと、ゲストに見せたポインタの表。
    objects: object::Objects,
    /// 消えたオブジェクトに付いていた、まだ手放していないゲストのオブジェクト。
    farewells: Vec<u32>,
}

pub(in crate::win) use self::adapter::SOFTWARE as SOFTWARE_ADAPTER;

/// S_FALSE。
pub(in crate::win) const S_FALSE: u32 = 1;
/// E_NOINTERFACE。
pub(in crate::win) const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
pub(in crate::win) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
pub(in crate::win) const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_FAIL。
pub(in crate::win) const E_FAIL: u32 = 0x8000_4005;
/// DXGI_ERROR_INVALID_CALL。
pub(in crate::win) const INVALID_CALL: u32 = 0x887A_0001;
/// DXGI_ERROR_NOT_FOUND。
pub(in crate::win) const NOT_FOUND: u32 = 0x887A_0002;
/// DXGI_ERROR_UNSUPPORTED。
pub(in crate::win) const UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_SDK_COMPONENT_MISSING。
pub(in crate::win) const SDK_COMPONENT_MISSING: u32 = 0x887A_002D;
/// DXGI_ERROR_MORE_DATA。
const MORE_DATA: u32 = 0x887A_0003;

impl crate::win::ctx::DllState for Dxgi {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.dxgi, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.dxgi
    }

    const SETTLE: Option<crate::win::ctx::Settle<Self>> = Some(private::settle);
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Dxgi`] の [`crate::win::api::Dll::tables`])。win/dxgi/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &factory::APIS,
];

impl crate::win::ctx::SetsLastError for Dxgi {}
