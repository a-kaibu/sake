//! D3DXCreateTextureFromFileInMemory・FromFileA・FromFileW と Ex の版。
//!
//! 画像の情報から大きさと形式を決めて [`super::texture`] の流れでテクスチャを作り、段ごとに面へ画素を書く。呼ぶ方法と順は
//! guest/d3dxtexfile.golden と guest/d3dxtexpath.golden の通り。画素の直し方は [`sake_d3dx9_core::load`] にある。一つ呼ぶごとに [`Job`] を続きに入れて待つ。
//! 画像はゲストのメモリから使うたびに読み直す。ファイルの版は、読み終えた中身をゲストのヒープに置いて同じ流れに入り、答えるときに解く。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Answered, Pending, Reply, Whole};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Hinstance, Color, ComObject, Extent as Side, Flags, D3dFormat, ValueType};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use kome::IoId;
use super::resource;
use super::needs;
use sake_kernel32::folders::Chars;
use sake::win::leaf::{self, Finished};
use sake::win::state;
use sake::win::error::WinError;
use sake_d3dx9_core::address::{Rows, Slices, Stride};
use sake_d3dx9_core::bitmap::{self, Bitmap, MipFilter, Place, Unread};
use sake_d3dx9_core::dxt::{self, Codec};
use sake_d3dx9_core::image::{self, FileFormat, Info, Resource};
use sake_d3dx9_core::load::{self as rules, Cells, Colors, Filter, Format, Image, Refused, Solid};
use sake_d3dx9_core::texture::Extent;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::reading;
use sake::win::step::{ended, halted};
use sake_d3dx9_core::calls::{self, blocks_made};
use super::shader::memory;
use super::{D3dx9, cases::D3dx9Case, profile::Asked, texture, texture::{DEVICE9EX, Shape}};

mod begin;
mod job;
mod memory;
mod named;
mod paint;
mod returned;
mod types;

use begin::*;
pub(super) use begin::{created, released, resumed, settled};
pub use job::{Job, Step};
use memory::*;
use named::*;
use paint::*;
pub(super) use returned::returned;
pub use types::{Ask, Made, Reading, ResourceName, Source, Surface};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 30] = [
    api!(D3dx9, "D3DXCreateTextureFromFileA", from_file_a),
    api!(D3dx9, "D3DXCreateTextureFromFileExA", from_file_ex_a),
    api!(D3dx9, "D3DXCreateTextureFromFileExW", from_file_ex_w),
    api!(D3dx9, "D3DXCreateTextureFromFileW", from_file_w),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemory", from_memory),
    api!(D3dx9, "D3DXCreateTextureFromFileInMemoryEx", from_memory_ex),
    api!(D3dx9, "D3DXCreateTextureFromResourceA", from_resource_a),
    api!(D3dx9, "D3DXCreateTextureFromResourceExA", from_resource_ex_a),
    api!(D3dx9, "D3DXCreateTextureFromResourceExW", from_resource_ex_w),
    api!(D3dx9, "D3DXCreateTextureFromResourceW", from_resource_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileA", cube_from_file_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExA", cube_from_file_ex_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceA", cube_from_resource_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExA", cube_from_resource_ex_a),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileW", cube_from_file_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileExW", cube_from_file_ex_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceW", cube_from_resource_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromResourceExW", cube_from_resource_ex_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileA", volume_from_file_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExA", volume_from_file_ex_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceA", volume_from_resource_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExA", volume_from_resource_ex_a),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileW", volume_from_file_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileExW", volume_from_file_ex_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceW", volume_from_resource_w),
    api!(D3dx9, "D3DXCreateVolumeTextureFromResourceExW", volume_from_resource_ex_w),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemory", cube_from_memory),
    api!(D3dx9, "D3DXCreateCubeTextureFromFileInMemoryEx", cube_from_memory_ex),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemory", volume_from_memory),
    api!(D3dx9, "D3DXCreateVolumeTextureFromFileInMemoryEx", volume_from_memory_ex),
];

/// D3DERR_INVALIDCALL でない失敗。立方体でない画像の立方体テクスチャ (guest/d3dxtexcube.golden)。
const E_FAIL: u32 = 0x8000_4005;
/// キューブの面の数。
const FACES: u32 = 6;

const NAME: &str = "D3DXCreateTextureFromFileInMemory";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// D3DX_DEFAULT。
const DEFAULT: u32 = 0xFFFF_FFFF;
/// D3DX_DEFAULT_NONPOW2。
const NONPOW2: u32 = 0xFFFF_FFFE;
/// D3DX_FROM_FILE。
const FROM_FILE: u32 = 0xFFFF_FFFD;
/// D3DPOOL_DEFAULT。
const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
const POOL_SYSTEMMEM: u32 = 2;
/// D3DFMT_A8P8 と D3DFMT_P8。
const A8P8: u32 = 40;
const P8: u32 = 41;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_READONLY。
const READONLY: u32 = 0x10;
/// D3DX_FILTER_BOX。下の段の D3DX_DEFAULT のフィルタ。
const BOX: u32 = 5;

/// IUnknown の表の欄。
const QUERY_INTERFACE: u32 = 0;
const ADD_REF: u32 = 1;
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の表の CreateTexture と UpdateTexture の欄。
const CREATE_TEXTURE: u32 = 23;
const UPDATE_TEXTURE: u32 = 31;
/// IDirect3DVolume9 の表の GetDesc・LockBox・UnlockBox の欄。
const VOLUME_DESC: u32 = 8;
const LOCK_BOX: u32 = 9;
const UNLOCK_BOX: u32 = 10;
/// D3DVOLUME_DESC のバイト数。
const VOLUME_DESC_BYTES: usize = 28;
/// IDirect3DTexture9 の表の GetType・GetLevelCount・GetSurfaceLevel の欄。立方体の GetCubeMapSurface と立体の GetVolumeLevel も同じ欄。
const GET_TYPE: u32 = 10;
const GET_LEVEL_COUNT: u32 = 13;
const GET_SURFACE_LEVEL: u32 = 18;
/// IDirect3DSurface9 の表の GetDesc・LockRect・UnlockRect の欄。
const GET_DESC: u32 = 12;
const LOCK_RECT: u32 = 13;
const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 32;
