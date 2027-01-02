//! 画面へ出す鎖 (IDXGISwapChain3) の、作り方と出すことと大きさ。
//!
//! 実機 (guest/d3d11swap.golden・d3d11output.golden・dxgilegacy.golden): 鎖は装置の見せる参照を一つ、工場の見せる参照を二つ持つ。
//! 裏の面は鎖が内に持ち、見せている間は鎖の見せる参照を一つ持つ。裏の面か、それを見る見え方をゲストが持っていれば大きさは変わらない。

use sake_raster::shown::Shaded;
use sake_winapi::args::{ComObject, Hwnd};
use sake_winapi::step::{Ask, Halt};
use sake_winapi::wait::Wait;

use super::{Chain, Kind};
use super::lookup::{missing, object_of};
use super::parts::Resource;
use super::resources::found;
use super::device::Device;
use crate::faces::Face;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};

pub mod founding;
pub mod fullscreen;
pub mod pacing;
pub mod resizing;
pub mod showing;
pub mod spec;

/// DXGI_ERROR_INVALID_CALL。
pub(super) const INVALID_CALL: u32 = 0x887A_0001;

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

/// 鎖の方法の、窓とゲストの区画への頼み。
#[derive(Debug)]
pub enum Screen {
    /// 窓の見え方。答えは [`Seen::Window`] か [`Seen::Missing`]。
    Face(Hwnd),
    /// 装置 `device` に鎖と裏の面を置いて、鎖の面を見せる。答えは面の番地。
    Found {
        /// 装置。
        device: Id,
        /// 鎖。
        chain: Box<Chain>,
        /// 裏の面。
        buffer: Box<Resource>,
    },
    /// 呼んだスレッドを期限まで待たせる。答えは 0。
    Wait(Wait),
    /// 裏の面の画素を窓に見せる。答えは 0。
    Show {
        /// 窓。
        window: Hwnd,
        /// 見せる面。
        face: Box<Shaded>,
    },
    /// 窓の中の寸法を変える。呼んだ関数へは、窓の手続きが済んでから戻る。
    Resize {
        /// 窓。
        window: Hwnd,
        /// 中の幅と高さ。
        size: [u32; 2],
    },
    /// 装置と直ちの文脈を置いて、求められた面を見せる。答えは [`Seen::Opened`]。
    Open(Box<Opening>),
    /// 全画面にする前の窓の形。答えは [`Seen::Shape`] か [`Seen::Missing`]。
    Shape(Hwnd),
    /// 窓を全画面にする。窓の手続きが済んでから答えが届く。答えは [`Seen::Done`]。
    Enter(Hwnd, fullscreen::Entry),
    /// 全画面の窓を戻す。答えは [`Seen::Done`]。
    Leave {
        /// 窓。
        window: Hwnd,
        /// 全画面の前の形。
        restore: fullscreen::Restore,
    },
    /// 画面の大きさ。答えは [`Seen::Window`] (見える、画面の幅と高さ)。
    Display,
    /// 鎖の裏の面を新しい面に替える。文脈に結び付いた前の面の見え方は外れる。答えは 0。
    Replace {
        /// 鎖。
        chain: Id,
        /// 前の裏の面。
        old: Id,
        /// 新しい裏の面。
        buffer: Box<Resource>,
    },
}

/// 置いて見せる装置。
#[derive(Debug)]
pub struct Opening {
    /// 持ち主のアダプタ。無ければソフトウェアの描画器を新しい工場の下に置く。
    pub adapter: Option<Id>,
    /// 装置。
    pub device: Device,
    /// 装置の面を見せるなら、その面。
    pub face: Option<Face>,
    /// 直ちの文脈を見せる。
    pub context: bool,
    /// 装置を作ったことを記録する (後のモジュールの一覧が見る)。
    pub mark: bool,
    /// 装置に作る鎖と裏の面。
    pub chain: Option<(Box<Chain>, Box<Resource>)>,
}

/// [`Screen`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 窓が無い。
    Missing,
    /// 窓が見えるかと、中の幅と高さ。
    Window {
        /// 見える。
        visible: bool,
        /// 中の幅と高さ。
        size: [u32; 2],
    },
    /// 番地か 0。
    Done(u32),
    /// 窓の形。
    Shape(fullscreen::Restore),
    /// 見せた装置・直ちの文脈・鎖の番地 (見せなければ 0)。
    Opened {
        /// 装置。
        device: u32,
        /// 直ちの文脈。
        context: u32,
        /// 鎖。
        chain: u32,
    },
}

impl Ask for Screen {
    type Reply = Seen;
}

/// 面 `this` の鎖の番号と状態。
pub(super) fn chain_of(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, &Chain), Halt> {
    let (id, _) = found(objects, this)?;
    let Kind::SwapChain(chain) = &object_of(objects, id)?.kind else { return Err(Halt::Refused(D3d11CoreCase::NotChain.into())) };
    Ok((id, chain))
}

/// [`chain_of`] の番号 `id` の、書き換えられる状態。
pub(super) fn chain_mut(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Chain, Halt> {
    match &mut objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::SwapChain(chain) => Ok(chain),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) => Err(missing("鎖でないオブジェクト")),
    }
}

/// 鎖 `id` が内に持つ裏の面。
pub(super) fn buffer_of(objects: &Objects<Kind>, id: Id) -> Result<Id, Halt> {
    object_of(objects, id)?.held().first().copied().ok_or_else(|| missing("鎖の裏の面が無い"))
}

/// 答えが窓の見え方なら、それ。無い窓は拒む。
pub(super) fn window(seen: Seen) -> Result<(bool, [u32; 2]), Halt> {
    match seen {
        Seen::Window { visible, size } => Ok((visible, size)),
        Seen::Missing => Err(Halt::Refused(D3d11CoreCase::ChainWindow.into())),
        Seen::Done(_) | Seen::Shape(_) | Seen::Opened { .. } => Err(missing("窓の見え方でない答え")),
    }
}

/// 答えが番地か 0 なら、それ。
pub(super) const fn done(seen: Seen) -> Result<u32, Halt> {
    match seen {
        Seen::Done(word) => Ok(word),
        Seen::Missing | Seen::Window { .. } | Seen::Shape(_) | Seen::Opened { .. } => Err(missing("番地でない答え")),
    }
}

#[cfg(test)]
mod tests;
