//! D3DXCheckTextureRequirements と D3DXCreateTexture、そのキューブと立体の版。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数の表の方法を呼んで聞く (guest/d3dxtexture.golden)。
//! 一つ呼ぶごとに [`Job`] を続きに入れて待つ。形式と大きさを直す規則は [`sake_d3dx9_core::texture`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{ComObject, D3dFormat, Extent as Side, Flags, ValueType};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::texture::{self as rules, Extent, FORMATS, Fit, Kind, Limits, Supported};
use sake_save::Save;

use super::{D3dx9, file, profile::Asked};

mod types;
mod entry;
mod answers;

pub use types::{Goal, Job, Request, Shape, Step, Unit};
pub(in crate::d3dx9) use entry::*;
pub(in crate::d3dx9) use answers::*;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXCheckCubeTextureRequirements", check_cube_requirements),
    api!(D3dx9, "D3DXCheckTextureRequirements", check_requirements),
    api!(D3dx9, "D3DXCheckVolumeTextureRequirements", check_volume_requirements),
    api!(D3dx9, "D3DXCreateCubeTexture", create_cube_texture),
    api!(D3dx9, "D3DXCreateTexture", create_texture),
    api!(D3dx9, "D3DXCreateVolumeTexture", create_volume_texture),
];

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DERR_NOTAVAILABLE。
const NOTAVAILABLE: u32 = 0x8876_086A;
/// D3DPOOL_MANAGED。Direct3D 9Ex の装置では使えない。
const MANAGED: u32 = 1;
/// IID_IDirect3DDevice9Ex。
pub(super) const DEVICE9EX: [u8; 16] = [0xCE, 0x10, 0x8B, 0xB1, 0x49, 0x26, 0x5A, 0x40, 0x87, 0x0F, 0x95, 0xF7, 0x77, 0xD4, 0x31, 0x3A];

/// IUnknown の表の QueryInterface の欄。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の GetDirect3D の欄。
const GET_DIRECT3D: u32 = 6;
/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// IDirect3DDevice9 の表の GetDisplayMode の欄。
const GET_DISPLAY_MODE: u32 = 8;
/// IDirect3DDevice9 の表の CreateTexture の欄。
const CREATE_TEXTURE: u32 = 23;
/// IDirect3DDevice9 の表の CreateVolumeTexture の欄。
const CREATE_VOLUME_TEXTURE: u32 = 24;
/// IDirect3DDevice9 の表の CreateCubeTexture の欄。
const CREATE_CUBE_TEXTURE: u32 = 25;
/// IDirect3D9 の表の CheckDeviceFormat の欄。
const CHECK_DEVICE_FORMAT: u32 = 10;

/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = 304;
/// D3DDISPLAYMODE のバイト数。
const MODE_BYTES: usize = 16;
