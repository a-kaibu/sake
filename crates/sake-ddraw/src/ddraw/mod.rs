//! DirectDraw 7: ddraw.dll の `DirectDrawCreateEx` と、IDirectDraw7・IDirectDraw・
//! IDirectDrawSurface7・IDirectDrawPalette・IDirectDrawClipper の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。面の画素は
//! ゲストのメモリに置き、Lock はその番地を返す。主面への転送は、クリッパのウィンドウの面へ書いて
//! ホストへ見せる。返す値は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

pub(crate) use sake_ddraw_core::held::{Device, Device7, Early, VertexBuffer7, VertexBufferVersion};
pub(crate) use sake_ddraw_core::objects::{Kind, Object, Table};
pub(crate) use sake_ddraw_core::surface::Surface;
pub(crate) use sake_ddraw_core::planes::{Backing, Chain, Clipper, Entries, Held, Owner, Palette};

pub use sake_ddraw_core::cases;
mod classes;
pub mod api;
mod ask;
mod attach;
mod between;
mod clippers; pub mod cover; mod flip; mod gamma; mod lock; mod palettes; mod release; mod screen;
mod create;
pub(crate) mod drivers;
mod formats;
mod make;
pub(crate) mod faces;
mod lineup;
pub(crate) mod modes;
mod needs;
pub mod d3d;
use sake_ddraw_core::wire as desc;
pub(crate) mod query;
#[cfg(kani)]
mod proofs;
mod refs;
mod create_face;
mod unlink;
pub(crate) mod search;
mod tables;
mod surface;
mod tex;
mod transfer;
pub mod vtables;

use sake_user32::desk::Desk;
pub(crate) use sake_ddraw_core::devices::Rasterizer;
use sake_save::Save;



pub(crate) use sake_ddraw_core::creation::{DDSCAPS_ZBUFFER, DDSCAPS_PRIMARYSURFACE, DDSCAPS_TEXTURE, DDSCAPS_3DDEVICE, DDSCAPS_VIDEOMEMORY, DDSCAPS_LOCALVIDMEM};

/// プロセスの DirectDraw の状態: オブジェクトの表。
#[derive(Debug, Default, Save)]
pub struct Ddraw {
    pub(crate) table: Table,
}

impl std::ops::Deref for Ddraw {
    type Target = Table;

    fn deref(&self) -> &Table {
        &self.table
    }
}

impl std::ops::DerefMut for Ddraw {
    fn deref_mut(&mut self) -> &mut Table {
        &mut self.table
    }
}

sake::win::leaf::leaf!(Ddraw, Ddraw, continues cover::Next, over Desk, interfaces &vtables::INTERFACES, classes &classes::CLASSES);

/// この DLL の関数の表。win/ddraw/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &drivers::APIS,
];

impl sake::win::ctx::SetsLastError for Ddraw {}
