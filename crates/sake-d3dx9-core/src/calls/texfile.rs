//! D3DXCreateTextureFromFileInMemory・FromFile{A,W}・FromResource{A,W} と Ex の版。
//!
//! 画像の情報から大きさと形式を決めて [`super::texture`] の流れでテクスチャを作り、段ごとに面へ画素を書く。呼ぶ方法と順は
//! guest/d3dxtexfile.golden と guest/d3dxtexpath.golden の通り。画素の直し方は [`crate::load`] にある。一つ呼ぶごとに続きに入れて待つ。
//! ゲストのメモリの画像は使うたびに読み直す。ファイルの版は、読み終えた中身を続きが持つ。

use sake_save::Save;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Halt, Step};

use super::{Math, Need, texture};

mod begin;
mod entry;
mod faces;
mod paint;
mod returned;
#[cfg(test)]
mod tests;
mod types;

pub(in crate::calls) use begin::created;
pub use entry::*;
pub use types::{Ask, Job};
pub(in crate::calls) use types::Made;

/// テクスチャの関数の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Texturing {
    /// 画像のファイルを読んでいる。
    Reading(Ask),
    /// 画像の資源を引いている。
    Looking(Ask),
    /// 装置に形式と大きさを尋ねるか、作っている。
    Require(texture::Job),
    /// 作ったテクスチャに書いている。
    Paint(Job),
}

/// テクスチャの関数の一手。
pub(in crate::calls) type Next = Result<Step<Need, Texturing>, Halt>;

/// 頼みの答え `reply` から `next` の続きを進める。
pub(in crate::calls) fn resumed(mut state: Math<'_>, next: Texturing, reply: Returned) -> Next {
    let state = &mut state;
    match next {
        Texturing::Reading(ask) => begin::file_read(state, ask, reply),
        Texturing::Looking(ask) => begin::resource_found(state, ask, &reply),
        Texturing::Require(job) => texture::answers::returned(state, job, &reply),
        Texturing::Paint(job) => returned::returned(state, job, &reply),
    }
}

/// D3DERR_INVALIDCALL でない失敗。立方体でない画像の立方体テクスチャ (guest/d3dxtexcube.golden)。
pub(super) const E_FAIL: u32 = 0x8000_4005;
/// キューブの面の数。
pub(super) const FACES: u32 = 6;

/// D3DX_DEFAULT。
pub(super) const DEFAULT: u32 = 0xFFFF_FFFF;
/// D3DX_DEFAULT_NONPOW2。
pub(super) const NONPOW2: u32 = 0xFFFF_FFFE;
/// D3DX_FROM_FILE。
pub(super) const FROM_FILE: u32 = 0xFFFF_FFFD;
/// D3DPOOL_DEFAULT。
pub(super) const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub(super) const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub(super) const POOL_SYSTEMMEM: u32 = 2;
/// D3DFMT_A8P8 と D3DFMT_P8。
pub(super) const A8P8: u32 = 40;
pub(super) const P8: u32 = 41;
/// D3DLOCK_NOSYSLOCK。
pub(super) const NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_READONLY。
pub(super) const READONLY: u32 = 0x10;
/// D3DX_FILTER_BOX。下の段の D3DX_DEFAULT のフィルタ。
pub(super) const BOX: u32 = 5;

/// IUnknown の表の欄。
pub(super) const QUERY_INTERFACE: u32 = 0;
pub(super) const ADD_REF: u32 = 1;
pub(super) const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の CreateTexture と UpdateTexture の欄。
pub(super) const CREATE_TEXTURE: u32 = 23;
pub(super) const UPDATE_TEXTURE: u32 = 31;
/// IDirect3DVolume9 の表の GetDesc・LockBox・UnlockBox の欄。
pub(super) const VOLUME_DESC: u32 = 8;
pub(super) const LOCK_BOX: u32 = 9;
pub(super) const UNLOCK_BOX: u32 = 10;
/// D3DVOLUME_DESC のバイト数。
pub(super) const VOLUME_DESC_BYTES: usize = 28;
/// IDirect3DTexture9 の表の GetType・GetLevelCount・GetSurfaceLevel の欄。立方体の GetCubeMapSurface と立体の GetVolumeLevel も同じ欄。
pub(super) const GET_TYPE: u32 = 10;
pub(super) const GET_LEVEL_COUNT: u32 = 13;
pub(super) const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の表の GetDesc・LockRect・UnlockRect の欄。
pub(super) const GET_DESC: u32 = 12;
pub(super) const LOCK_RECT: u32 = 13;
pub(super) const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
pub(super) const DESC_BYTES: usize = 32;
