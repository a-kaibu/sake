//! D3DXCheckTextureRequirements と D3DXCreateTexture、そのキューブと立体の版。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数の表の方法を呼んで聞く (guest/d3dxtexture.golden)。
//! 一つ呼ぶごとに [`Job`] を続きに入れて待つ。形式と大きさを直す規則は [`crate::texture`] にある。

pub(in crate::calls) mod answers;
mod require;
#[cfg(test)]
mod tests;
mod types;

pub use require::*;
pub(in crate::calls) use types::Shape;
pub use types::Job;

/// D3DERR_INVALIDCALL。
pub(super) const INVALIDCALL: u32 = 0x8876_086C;
/// D3DERR_NOTAVAILABLE。
pub(super) const NOTAVAILABLE: u32 = 0x8876_086A;
/// D3DPOOL_MANAGED。Direct3D 9Ex の装置では使えない。
pub(super) const MANAGED: u32 = 1;
/// IID_IDirect3DDevice9Ex。
pub(in crate::calls) const DEVICE9EX: [u8; 16] = [0xCE, 0x10, 0x8B, 0xB1, 0x49, 0x26, 0x5A, 0x40, 0x87, 0x0F, 0x95, 0xF7, 0x77, 0xD4, 0x31, 0x3A];

/// IUnknown の表の QueryInterface の欄。
pub(super) const QUERY_INTERFACE: u32 = 0;
/// IUnknown の表の Release の欄。
pub(super) const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の GetDirect3D の欄。
pub(super) const GET_DIRECT3D: u32 = 6;
/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
pub(super) const GET_DEVICE_CAPS: u32 = 7;
/// IDirect3DDevice9 の表の GetDisplayMode の欄。
pub(super) const GET_DISPLAY_MODE: u32 = 8;
/// IDirect3DDevice9 の表の CreateTexture の欄。
pub(super) const CREATE_TEXTURE: u32 = 23;
/// IDirect3DDevice9 の表の CreateVolumeTexture の欄。
pub(super) const CREATE_VOLUME_TEXTURE: u32 = 24;
/// IDirect3DDevice9 の表の CreateCubeTexture の欄。
pub(super) const CREATE_CUBE_TEXTURE: u32 = 25;
/// IDirect3D9 の表の CheckDeviceFormat の欄。
pub(super) const CHECK_DEVICE_FORMAT: u32 = 10;

/// D3DCAPS9 のバイト数。
pub(super) const CAPS_BYTES: usize = 304;
/// D3DDISPLAYMODE のバイト数。
pub(super) const MODE_BYTES: usize = 16;
