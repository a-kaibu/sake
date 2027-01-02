//! DXGI と Direct3D 11 のオブジェクトの種類と状態。一つのオブジェクトの表 ([`crate::lives::Objects`]) が持つ。

use kome::ObjectId;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::faces::Shape;
use crate::lives::{self, Id};
use crate::watches::Watches;

pub mod asking;
pub mod binding;
pub mod capabilities;
pub mod chain;
pub mod child;
pub mod commands;
pub mod contents;
pub mod context;
pub mod creating;
pub mod describing;
pub mod factory;
pub mod lookup;
pub mod linking;
pub mod locking;
pub mod opening;
pub mod machine;
pub mod making;
pub mod device;
pub mod parts;
pub mod querying;
pub mod resources;
pub mod shading;
pub mod sharing;
pub mod swapping;
pub mod offering;
pub mod presenting;
pub mod watching;
pub mod polling;
pub mod settings;
pub mod shaping;
pub mod storing;
pub mod unknown;
pub mod viewing;
pub mod viewports;
#[cfg(test)]
mod testing;

use child::Child;
use device::Device;

/// オブジェクトの種類と状態。
#[derive(Debug, Save)]
pub enum Kind {
    /// IDXGIFactory6。
    Factory {
        /// CreateDXGIFactory1 の工場か (CreateDXGIFactory の工場は IDXGIFactory1 に答えない)。
        first: bool,
        /// 画面の状態の知らせの登録。
        watches: Watches,
    },
    /// IDXGIAdapter4。
    Adapter {
        /// 列挙の番号。
        index: usize,
        /// IDXGIAdapter3 の知らせの登録。
        watches: Watches,
    },
    /// IDXGIOutput。
    Output,
    /// IDXGISwapChain3。
    SwapChain(Box<Chain>),
    /// ID3D11Device3。
    Device(Box<Device>),
    /// ID3D11DeviceChild。
    Child(Child),
}

impl lives::Kind for Kind {
    fn holding(&self) -> Vec<Id> {
        match self {
            Kind::Child(child) => child.holding(),
            Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Vec::new(),
        }
    }
}

impl Kind {
    /// QueryInterface の答えを決める形。
    ///
    /// # 契約
    /// - 後: 種類の形 @test(sake::guests d3d11device::the_default_host_matches_windows)
    #[must_use]
    pub const fn shape(&self, multithread: bool) -> Shape {
        match self {
            Kind::Factory { first: false, .. } => Shape::Factory,
            Kind::Factory { first: true, .. } => Shape::Factory1,
            Kind::Adapter { .. } => Shape::Adapter,
            Kind::Output => Shape::Output,
            Kind::SwapChain(_) => Shape::SwapChain,
            Kind::Device(device) => device.shape(),
            Kind::Child(child) => child.shape(multithread),
        }
    }
}

/// 共有の資源の錠を待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub struct Acquiring {
    /// 待っている錠の資源。
    pub resource: Id,
    /// 錠を渡されると立つ合図。
    pub wake: ObjectId,
}

/// 装置の錠を待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub struct Entering {
    /// 待っている錠の装置。
    pub device: Id,
    /// 錠を渡されると立つ合図。
    pub wake: ObjectId,
}

/// 鎖の状態。
#[derive(Debug, Save)]
pub struct Chain {
    /// 出す先のウィンドウ。
    pub window: Hwnd,
    /// DXGI_SWAP_CHAIN_DESC1 の語。
    pub desc: [u32; 12],
    /// DXGI_SWAP_CHAIN_FULLSCREEN_DESC の語。
    pub full: [u32; 5],
    /// 出した数。
    pub presents: u32,
    /// 出した画面が見える時刻。
    pub queued: chain::pacing::Queue,
    /// 全画面にする前の窓の形 (全画面の間だけ)。
    pub restore: Option<chain::fullscreen::Restore>,
}
