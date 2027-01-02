//! 画素の置き場所と、面かテクスチャの一つの段。

use std::rc::Rc;

use sake_gdi32_core::dc::Lent;
use sake_num::host_len;
use sake_raster::drawing::Drawing;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::guest::Va;

use self::window::Opening;
use super::surface::Shape;

pub mod window;

/// D3DPOOL_DEFAULT。
pub const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub const POOL_SYSTEMMEM: u32 = 2;
/// D3DPOOL_SCRATCH。
pub const POOL_SCRATCH: u32 = 3;
/// D3DUSAGE_RENDERTARGET。
pub const USAGE_RENDERTARGET: u32 = 1;
/// D3DUSAGE_DEPTHSTENCIL。
pub const USAGE_DEPTHSTENCIL: u32 = 2;
/// D3DUSAGE_AUTOGENMIPMAP。
pub const USAGE_AUTOGEN: u32 = 0x400;
/// D3DUSAGE_DYNAMIC。
pub const USAGE_DYNAMIC: u32 = 0x200;
/// テクスチャの一番長い一辺。
pub const LARGEST: u32 = 0x4000;
/// 同時に据えられる描く先の数 (D3DCAPS9 の NumSimultaneousRTs)。
pub const TARGETS: u32 = 4;

/// 画素の置き場所。
#[derive(Debug, Save)]
pub enum Pixels {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    Guest(Va),
    /// CPU が Lock できない色の面。描く命令は、画素を読むまで溜める。
    Host(Drawing),
    /// 深度の面 (値を読む方法は無い) の標本の数と質。
    Depth([u32; 2]),
}

impl Pixels {
    /// ホストに置いた色の面。
    ///
    /// # 契約
    /// - 拒む: ホストに置いた色の面でなければ `None`
    /// - 後: 面の画素と溜めた命令 @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(&mut Self) -> Option<&mut Drawing>)]
    pub const fn host_mut(&mut self) -> Option<&mut Drawing> {
        match self {
            Pixels::Host(drawing) => Some(drawing),
            Pixels::Guest(_) | Pixels::Depth(_) => None,
        }
    }
}

/// 面かテクスチャの一つの段。
#[derive(Debug, Save)]
pub struct Image {
    /// 形。
    pub shape: Shape,
    /// 画素。
    pub pixels: Pixels,
    /// Lock か GetDC で貸しているか。
    pub hold: Hold,
    /// 描く命令に最後に渡した、ゲストのメモリの画素の写し。
    pub sent: Option<Rc<Vec<u8>>>,
    /// CPU が面の画素に届く方法。
    pub opening: Opening,
}

/// 面の画素を CPU に貸している形。一度に一つだけ。
#[derive(Debug, Default, Save)]
pub enum Hold {
    /// 貸していない。
    #[default]
    Free,
    /// Lock している。
    Locked,
    /// GetDC で DC を貸している。
    Dc(Lent),
}

impl Image {
    /// 画素 `pixels` を持つ、貸していない面。
    #[must_use]
    pub const fn new(shape: Shape, pixels: Pixels) -> Self {
        Image { shape, pixels, hold: Hold::Free, sent: None, opening: Opening::Shut }
    }

    /// D3DSURFACE_DESC の八語。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの標本の数と質、他は 0 の [`Shape::desc`] @test(sake::guests d3d9chain::the_default_host_matches_windows)
    #[must_use]
    pub const fn desc(&self) -> [u32; 8] {
        self.shape.desc(self.samples())
    }

    /// 標本の数と質。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの組、他は 0 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    #[must_use]
    pub const fn samples(&self) -> [u32; 2] {
        match self.pixels {
            Pixels::Depth(samples) => samples,
            Pixels::Guest(_) | Pixels::Host(_) => [0, 0],
        }
    }

    /// 深度の面が、大きさ `target` の標本を重ねない描く先を覆うか。
    ///
    /// # 契約
    /// - 後: 標本を重ねず、幅も高さも `target` 以上なら真 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    #[must_use]
    pub const fn covers(&self, target: Shape) -> bool {
        let [count, _] = self.samples();
        count == 0 && self.shape.width >= target.width && self.shape.height >= target.height
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 16 ビットに収まらないか、直す形式の画素の塊が 32 ビットに収まらなければ `None`
    /// - 後: 画素の全て 0 の、ホストに置いた面 @test(tests::a_hosted_surface_is_blank)
    #[must_use]
    pub fn hosted(shape: Shape) -> Option<Self> {
        let (width, height) = (u16::try_from(shape.width).ok()?, u16::try_from(shape.height).ok()?);
        let mut drawing = Drawing::new(Size { width, height }, shape.has_alpha());
        if let Some(format) = shape.converted() {
            // 0 の画素の塊も、色にすると 0 とは限らない (アルファの無い形式と DXT1 は不透明の黒)。
            let zeros = vec![0; host_len(shape.total_bytes()?)];
            drawing.write(|pixels| shape.unpack_part(format, &zeros, shape.bounds(), pixels).ok_or(())).ok()?;
        }
        Some(Image::new(shape, Pixels::Host(drawing)))
    }

    /// 単独の面が持つゲストのメモリの領域の先頭。
    #[must_use]
    pub const fn memory(&self) -> Option<Va> {
        match self.pixels {
            Pixels::Guest(base) => Some(base),
            Pixels::Host(_) | Pixels::Depth(_) => None,
        }
    }

    /// 面の持つゲストのメモリの領域の先頭: 画素を置く領域か、画素を見せる窓。
    ///
    /// # 契約
    /// - 後: 面が消えるときに返す領域 @test(sake::guests d3d9rtlock::the_default_host_matches_windows)
    #[must_use]
    pub const fn region(&self) -> Option<Va> {
        match (self.memory(), self.opening) {
            (Some(base), _) | (None, Opening::Window(base)) => Some(base),
            (None, Opening::Shut | Opening::Depth) => None,
        }
    }

    /// GetDC で DC を貸しているか。
    ///
    /// # 契約
    /// - 後: DC を貸していれば真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    #[must_use]
    pub const fn drawn_on(&self) -> bool {
        matches!(self.hold, Hold::Dc(_))
    }

    /// 立体の段に Lock の印を付ける。
    ///
    /// # 契約
    /// - 前: 貸していない @caller
    /// - 後: Lock している @test(sake::guests d3d9volume::the_default_host_matches_windows)
    pub const fn hold_locked(&mut self) {
        self.hold = Hold::Locked;
    }

    /// Lock を解く。
    ///
    /// # 契約
    /// - 後: Lock していれば解いて真、他は何も変えず偽 @test(sake::guests d3d9volume::the_default_host_matches_windows)
    pub const fn release_lock(&mut self) -> bool {
        let locked = matches!(self.hold, Hold::Locked);
        if locked {
            self.hold = Hold::Free;
        }
        locked
    }

    /// Lock も GetDC もしていないか。
    ///
    /// # 契約
    /// - 後: 画素を貸していなければ真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    #[must_use]
    pub const fn idle(&self) -> bool {
        matches!(self.hold, Hold::Free)
    }
}

#[cfg(test)]
mod tests;
