//! Direct3D 12 (d3d12.dll) の表の行と、処理の関数 ([`sake_d3d12_core::calls`]) の借りる状態と、頼みの運び方。

mod carry;
mod views;
pub mod vtables;

use sake::win::api::{Api, api};
use sake_d3d12_core::calls::create::CreateDevice;
use sake_d3d12_core::calls::lookup::{Entering, GetDebugInterface, GetInterface, enable_experimental_features};
use sake_d3d12_core::calls::reader::{CreateRootSignatureDeserializer, CreateVersionedRootSignatureDeserializer};
use sake_d3d12_core::calls::signature::{SerializeRootSignature, SerializeVersionedRootSignature};
use sake_d3d12_core::object::Runtime;
use sake_save::Save;
use sake_user32::desk::Desk;

use crate::d3dcompiler::D3dcompiler;
use views::{calls, guest};

pub mod cases {
    //! d3d12 の、扱わない使い方 ([`sake_d3d12_core::cases`])。
    pub use sake_d3d12_core::cases::D3d12Case;
}

/// d3d12.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3d12 {
    /// オブジェクトと、装置と実験の機能の記録。
    runtime: Runtime,
}

/// 実装している d3d12 の関数。
pub static APIS: [Api; 8] = [
    api!(D3d12, "D3D12CreateDevice", narrow step(calls) CreateDevice),
    api!(D3d12, "D3D12CreateRootSignatureDeserializer", narrow step(calls) CreateRootSignatureDeserializer),
    api!(D3d12, "D3D12CreateVersionedRootSignatureDeserializer", narrow step(calls) CreateVersionedRootSignatureDeserializer),
    api!(D3d12, "D3D12EnableExperimentalFeatures", narrow pure(calls) enable_experimental_features),
    api!(D3d12, "D3D12GetDebugInterface", narrow step(calls) Entering<GetDebugInterface>),
    api!(D3d12, "D3D12GetInterface", narrow step(calls) Entering<GetInterface>),
    api!(D3d12, "D3D12SerializeRootSignature", narrow step(guest) SerializeRootSignature),
    api!(D3d12, "D3D12SerializeVersionedRootSignature", narrow step(guest) SerializeVersionedRootSignature),
];

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[
    &APIS,
];

sake::win::leaf::leaf!(D3d12, D3d12, over Desk, beside D3dcompiler, interfaces &vtables::INTERFACES);

impl sake::win::ctx::SetsLastError for D3d12 {}
