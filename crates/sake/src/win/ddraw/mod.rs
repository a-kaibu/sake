//! DirectDraw 7: ddraw.dll の `DirectDrawCreateEx` と、IDirectDraw7・IDirectDraw・
//! IDirectDrawSurface7・IDirectDrawPalette・IDirectDrawClipper の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`super::com`]) で、その番地から状態を引く。面の画素は
//! ゲストのメモリに置き、Lock はその番地を返す。主面への転送は、クリッパのウィンドウの面へ書いて
//! ホストへ見せる。返す値は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

pub mod api;
pub mod blit;
mod desc;
mod surface;
pub mod vtables;

use std::collections::BTreeMap;

use blit::{Format, Plane, Rect};

use super::user::Hwnd;

/// 一つのオブジェクト。
#[derive(Debug)]
pub(crate) struct Object {
    /// 参照の数。
    pub(crate) refs: u32,
    /// 種類と状態。
    pub(crate) kind: Kind,
}

/// オブジェクトの種類。
#[derive(Debug)]
pub(crate) enum Kind {
    /// IDirectDraw7。
    Device(Device),
    /// 同じ DirectDraw の古い IDirectDraw。参照の数は別に数える。
    Legacy {
        /// IDirectDraw7 のオブジェクト。
        device: u32,
    },
    /// IDirectDrawSurface7。
    Surface(Surface),
    /// IDirectDrawPalette。
    Palette(Palette),
    /// IDirectDrawClipper。
    Clipper(Clipper),
}

/// DirectDraw の状態。
#[derive(Debug, Default)]
pub(crate) struct Device {
    /// SetCooperativeLevel (DDSCL_NORMAL) で決めたウィンドウ。
    pub(crate) level: Option<Hwnd>,
    /// 主面。
    pub(crate) primary: Option<u32>,
    /// 古い IDirectDraw のオブジェクト。
    pub(crate) legacy: Option<u32>,
    /// このオブジェクトから作った、生きている面・色表・クリッパの数。
    pub(crate) children: u32,
}

/// 面の役目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// 主面 (画面)。画素のメモリを持たない。
    Primary,
    /// オフスクリーン面。画素はゲストのメモリにある。
    Offscreen {
        /// 画素の先頭の番地。
        pixels: u32,
        /// 確保した長さ。
        reserved: u32,
        /// ビデオメモリの面か (DDSCAPS_SYSTEMMEMORY を指定しなかった)。
        video: bool,
    },
}

/// Lock の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Locked {
    /// 面の全体 (矩形に NULL)。
    Whole,
    /// 矩形。
    Rect(Rect),
}

/// 面の状態。
#[derive(Debug)]
pub(crate) struct Surface {
    /// 作った DirectDraw。
    pub(crate) device: u32,
    /// 役目。
    pub(crate) role: Role,
    /// 画素の並び。
    pub(crate) plane: Plane,
    /// Lock の状態。
    pub(crate) locked: Option<Locked>,
    /// 転送元の色のキー (DDCKEY_SRCBLT)。
    pub(crate) key: Option<u32>,
    /// 付けた色表。
    pub(crate) palette: Option<u32>,
    /// 付けたクリッパ。
    pub(crate) clipper: Option<u32>,
}

impl Surface {
    /// DDSCAPS の値 (実機: 主面 0x1000C200、システムメモリ 0x840、ビデオメモリ 0x10004040)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 面の役割の DDSCAPS (主面・システムメモリ・ビデオメモリの実機の値)
    pub(crate) const fn caps(&self) -> u32 {
        match self.role {
            Role::Primary => DDSCAPS_LOCALVIDMEM | DDSCAPS_VISIBLE | DDSCAPS_VIDEOMEMORY | DDSCAPS_PRIMARYSURFACE,
            Role::Offscreen { video: false, .. } => DDSCAPS_SYSTEMMEMORY | DDSCAPS_OFFSCREENPLAIN,
            Role::Offscreen { video: true, .. } => DDSCAPS_LOCALVIDMEM | DDSCAPS_VIDEOMEMORY | DDSCAPS_OFFSCREENPLAIN,
        }
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 面の画素の形式
    pub(crate) const fn format(&self) -> Format {
        self.plane.format()
    }
}

/// 色表の状態。
#[derive(Debug)]
pub(crate) struct Palette {
    /// 作った DirectDraw。
    pub(crate) device: u32,
    /// 256 色の PALETTEENTRY (赤・緑・青・フラグ)。
    pub(crate) entries: Vec<[u8; 4]>,
}

/// クリッパの状態。
#[derive(Debug)]
pub(crate) struct Clipper {
    /// 作った DirectDraw。
    pub(crate) device: u32,
    /// SetHWnd のウィンドウ。
    pub(crate) hwnd: Option<Hwnd>,
}

/// プロセスの DirectDraw のオブジェクト: ゲストの番地から状態へ。
#[derive(Debug, Default)]
pub struct Ddraw {
    pub(crate) objects: BTreeMap<u32, Object>,
}

pub(crate) const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
pub(crate) const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
pub(crate) const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
pub(crate) const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
pub(crate) const DDSCAPS_VISIBLE: u32 = 0x8000;
pub(crate) const DDSCAPS_LOCALVIDMEM: u32 = 0x1000_0000;
