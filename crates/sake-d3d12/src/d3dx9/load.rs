//! D3DXLoadSurfaceFromMemory と、画像から読む D3DXLoadSurfaceFromFile{InMemory,A,W}・D3DXLoadSurfaceFromResource{A,W}。
//!
//! 面はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に GetDesc、LockRect、AddRef、UnlockRect、Release を呼ぶ
//! (guest/d3dxload.golden)。一つ呼ぶごとに [`Job`] を続きに入れて待つ。画素の直し方は [`sake_d3dx9_core::load`] にある。
//!
//! 画像から読む版は、画像を読めるか確かめて情報を書き、読む矩形を画像の中で確かめてから面を呼ぶ (guest/d3dxloadfile.golden)。

use sake_geom::{Rect, Size};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Capacity, Color, ComObject, D3dFormat, DataLength, Flags, Hinstance};
use sake::win::error::WinError;
use sake_kernel32::folders::Chars;
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Whole};
use kome::IoId;
use sake_d3dx9_core::address::{Rows, Stride, extent, signed_extent};
use sake_d3dx9_core::bitmap::{self, Bitmap, Part, Unread};
use sake_d3dx9_core::dxt::{self, Codec};
use sake_d3dx9_core::image::{self, Info};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::load::{self as rules, Colors, Filter, Format, Image, Refused};
use sake_d3dx9_core::texture::FORMATS;
use sake_save::Save;

use super::file::{self, ResourceName};
use super::from_surface;
use super::image as reading;
use super::{D3dx9, cases::D3dx9Case, needs, profile::Asked, resource};

mod types;
mod entry;
mod store;

pub use types::{After, Job, Locked, Pixels, Reading, Request, Step, Target, Wish};
pub(in crate::d3dx9) use entry::*;
pub(in crate::d3dx9) use store::*;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 6] = [
    api!(D3dx9, "D3DXLoadSurfaceFromFileA", from_file_a),
    api!(D3dx9, "D3DXLoadSurfaceFromFileInMemory", from_file_in_memory),
    api!(D3dx9, "D3DXLoadSurfaceFromFileW", from_file_w),
    api!(D3dx9, "D3DXLoadSurfaceFromMemory", load_surface_from_memory),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceA", from_resource_a),
    api!(D3dx9, "D3DXLoadSurfaceFromResourceW", from_resource_w),
];

const NAME: &str = "D3DXLoadSurfaceFromMemory";
/// 画像から読む版の名前 (扱わない場合の知らせに使う)。
const PICTURE_NAME: &str = "D3DXLoadSurfaceFromFileInMemory";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// E_FAIL。知らない形式の画素。
const E_FAIL: u32 = 0x8000_4005;
/// D3DLOCK_NOSYSLOCK。
const NOSYSLOCK: u32 = 0x800;
/// IUnknown の表の AddRef の欄。
const ADD_REF: u32 = 1;
/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DSurface9 の表の GetDesc の欄。
const GET_DESC: u32 = 12;
/// IDirect3DSurface9 の表の LockRect の欄。
const LOCK_RECT: u32 = 13;
/// IDirect3DSurface9 の表の UnlockRect の欄。
const UNLOCK_RECT: u32 = 14;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 32;
