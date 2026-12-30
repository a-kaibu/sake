//! 装置の状態。

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::faces::Shape;
use crate::gate::Gate;
use crate::ten::Support;

/// D3D11_CREATE_DEVICE_SINGLETHREADED と D3D10_CREATE_DEVICE_SINGLETHREADED。
pub const SINGLE_THREADED: u32 = 1;

/// D3D10_DRIVER_TYPE_NULL。
pub const NULL_TEN: u32 = 2;

/// D3D11_CREATE_DEVICE_BGRA_SUPPORT。
pub const BGRA_SUPPORT: u32 = 0x20;

/// 装置の状態。
#[derive(Debug, Save)]
pub struct Device {
    /// 能力の段 (D3D_FEATURE_LEVEL)。
    pub level: u32,
    /// 作った旗 (D3D11_CREATE_DEVICE_FLAG)。
    pub flags: u32,
    /// 描画器の中の誤りを例外にする旗 (D3D11_RAISE_FLAG)。
    pub raise: u32,
    /// 描画器の仕事の順 (IDXGIDevice の GPUThreadPriority)。
    pub urgency: i32,
    /// 出すのを待つ画面の数の上限 (IDXGIDevice1 の MaximumFrameLatency)。
    pub latency: u32,
    /// D3D10CreateDevice で作った装置の、ドライバの種類 (D3D10_DRIVER_TYPE)。D3D11 の装置は `None`。
    pub ten: Option<u32>,
    /// ID3D10Multithread::SetMultithreadProtected で決めた守りの旗。決めていなければ `None`。
    pub protected: Option<bool>,
    /// ID3D10Multithread::Enter の錠。
    pub gate: Gate<ThreadId>,
}

/// 作った装置の、出すのを待つ画面の数の上限。
pub const LATENCY: u32 = 3;

/// 形式と、その形式の D3D11 の使い道の旗。
#[derive(Clone, Copy, Debug)]
pub struct FormatUse {
    /// DXGI の形式。
    pub format: u32,
    /// D3D11_FORMAT_SUPPORT の旗。
    pub support: u32,
}

impl Device {
    /// D3D10 の装置としての、D3D11 の旗が `support` の形 `format` の旗。
    #[must_use]
    pub const fn ten_support(&self, ask: FormatUse) -> u32 {
        crate::ten::format_support(Support { format: ask.format, level: self.level, uses: ask.support })
    }

    /// D3D10 の装置としての頂点のバッファの口の数。
    #[must_use]
    pub const fn vertex_slots(&self) -> u32 {
        crate::ten::vertex_slots(self.level)
    }

    /// 青が先の形式で描けるか (D3D11_CREATE_DEVICE_BGRA_SUPPORT)。
    #[must_use]
    pub const fn draws_bgra(&self) -> bool {
        self.flags & BGRA_SUPPORT != 0
    }

    /// 何も描かないドライバ (D3D10_DRIVER_TYPE_NULL) の装置か。
    #[must_use]
    pub const fn draws_nothing(&self) -> bool {
        matches!(self.ten, Some(NULL_TEN))
    }

    /// 能力の段 (D3D_FEATURE_LEVEL)。
    #[must_use]
    pub const fn level(&self) -> u32 {
        self.level
    }

    /// D3D10 の装置か。
    #[must_use]
    pub const fn is_ten(&self) -> bool {
        self.ten.is_some()
    }

    /// 守りの旗。初めは D3D10 の装置だけが立っている (guest/d3d10mt.golden)。
    ///
    /// # 契約
    /// - 後: 決めていなければ装置が D3D10 のものか @test(sake::guests d3d10mt::the_default_host_matches_windows)
    #[must_use]
    pub fn protected(&self) -> bool {
        self.protected.absent_with(Absent::Unset, || self.ten.is_some())
    }

    /// 守りの旗を決めて、前の旗を返す。
    ///
    /// # 契約
    /// - 後: 旗は `on` で、返すのは前の旗 @test(sake::guests d3d10mt::the_default_host_matches_windows)
    pub fn protect(&mut self, on: bool) -> bool {
        let before = self.protected();
        self.protected = Some(on);
        before
    }

    /// QueryInterface の形。
    ///
    /// # 契約
    /// - 後: D3D10 の装置は ten、SINGLETHREADED の旗が無ければ multithread @test(sake::guests d3d10make::the_default_host_matches_windows)
    #[must_use]
    pub const fn shape(&self) -> Shape {
        Shape::Device { ten: self.ten.is_some(), multithread: self.multithread() }
    }

    /// 直ちの文脈も含め、複数のスレッドの守りを持つか (SINGLETHREADED の旗が無い)。
    #[must_use]
    pub const fn multithread(&self) -> bool {
        self.flags & SINGLE_THREADED == 0
    }
}

#[cfg(test)]
mod tests;
