//! ビットマップ: DIB セクション、装置のビットマップ、Windows の絵の写し。

use sake_save::Save;
use sake_winapi::guest::Va;

use super::Spare;
use crate::surface::{Layout, Quad, Rgb};

/// DIB セクション。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Dib {
    /// 画素のメモリ (ゲストの中)。
    pub bits: Va,
    /// 確保したメモリの長さ (ページの倍数)。
    pub mapped: u32,
    /// 大きさと並び。
    pub layout: Layout,
    /// 色表 (8 ビットのとき)。
    pub palette: Vec<Quad>,
}

/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Bitmap {
    /// DC の作成時に選ばれている 1×1 の白黒ビットマップ。
    Default,
    /// DIB セクション。
    Dib(Dib),
    /// 装置のビットマップ (CreateCompatibleBitmap)。画素は sake の中に持つ。
    Device(Device),
    /// Windows の絵 (システムのカーソル) の色の面の写し。絵は Windows のもので、大きさだけを持つ。
    /// 画素に触れる関数は、この形を必ず見分けて止まる。
    Artwork(Artwork),
}

impl Bitmap {
    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: 既定のビットマップは 1×1、DIB セクションは並びの幅と高さ、装置のビットマップは作った幅と高さ @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn size(&self) -> sake_geom::Size<u32> {
        match self {
            Self::Default => sake_geom::Size { width: 1, height: 1 },
            Self::Dib(dib) => sake_geom::Size { width: dib.layout.width(), height: dib.layout.height() },
            Self::Device(Device { width, height, .. }) | Self::Artwork(Artwork { width, height }) => sake_geom::Size { width: *width, height: *height },
        }
    }
}

/// 装置のビットマップの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// 画面と同じ 32 ビット (画面かウィンドウの DC から作った)。
    Screen,
    /// 白黒の 1 ビット (既定のビットマップを選んだメモリ DC から作った)。
    Mono,
}

/// 装置のビットマップ: 大きさ、形式、上の行から並べた画素の色。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Device {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 形式。
    pub format: Format,
    /// 画素の色 (幅 × 高さ、上の行から)。
    pub pixels: Vec<Rgb>,
    /// 画素の上の 8 ビット。
    pub spare: Spare,
}

/// Windows の絵の写しの、画面と同じ 32 ビットのビットマップの大きさ (画素)。
///
/// 絵は Windows のもので、sake は画素を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Artwork {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}
