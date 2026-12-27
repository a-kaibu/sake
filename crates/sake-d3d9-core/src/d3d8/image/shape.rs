//! 面か立体の段の形と、その並びの大きさと説明の語。

use sake_raster::geom::Rect;
use sake_save::Save;
use super::{Area, Packing, packing};

/// 面か立体の段の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    /// 形式 (D3DFORMAT)。
    #[save(1)]
    pub format: u32,
    /// 使い道 (D3DUSAGE_*)。
    #[save(2)]
    pub usage: u32,
    /// 置き場所 (D3DPOOL)。
    #[save(3)]
    pub pool: u32,
    /// 標本の数 (D3DMULTISAMPLE_TYPE)。
    #[save(4)]
    pub samples: u32,
    /// 幅。
    #[save(5)]
    pub width: u32,
    /// 高さ。
    #[save(6)]
    pub height: u32,
    /// 奥行。面は 1。
    #[save(7)]
    pub depth: u32,
}

impl Shape {
    /// 塊の並びの (一行のバイト数、行の数)。行のバイト数は 4 の倍数に切り上げる。
    ///
    /// # 契約
    /// - 拒む: 並びの無い形式か、32 ビットに収まらなければ `None`
    /// - 後: 塊を単位にした行の幅と行の数 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[must_use]
    pub fn rows(self) -> Option<(u32, u32)> {
        let Packing { side, bytes } = packing(self.format)?;
        let pitch = self.width.div_ceil(side).checked_mul(bytes)?.checked_next_multiple_of(4)?;
        Some((pitch, self.height.div_ceil(side)))
    }

    /// 奥行の一枚ぶんの画素のバイト数。
    ///
    /// # 契約
    /// - 拒む: [`Self::rows`] の拒むものか、32 ビットに収まらなければ `None`
    /// - 後: 行の幅と行の数の積 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
    #[must_use]
    pub fn slice_bytes(self) -> Option<u32> {
        let (pitch, rows) = self.rows()?;
        pitch.checked_mul(rows)
    }

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: [`Self::rows`] の拒むものか、32 ビットに収まらなければ `None`
    /// - 後: 行の幅と行の数と奥行の積 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    #[must_use]
    pub fn bytes(self) -> Option<u32> {
        self.slice_bytes()?.checked_mul(self.depth)
    }

    /// D3DSURFACE_DESC の八語。`size` は見せるバイト数。
    ///
    /// # 契約
    /// - 後: 形式、D3DRTYPE_SURFACE (1)、使い道、置き場所、`size`、標本の数、幅、高さ @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_descriptions)
    #[must_use]
    pub const fn surface_desc(self, size: u32) -> [u32; 8] {
        [self.format, 1, self.usage, self.pool, size, self.samples, self.width, self.height]
    }

    /// D3DVOLUME_DESC の八語。
    ///
    /// # 契約
    /// - 拒む: [`Self::bytes`] の拒むもの
    /// - 後: 形式、D3DRTYPE_VOLUME (2)、使い道、置き場所、バイト数、幅、高さ、奥行 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_descriptions)
    #[must_use]
    pub fn volume_desc(self) -> Option<[u32; 8]> {
        Some([self.format, 2, self.usage, self.pool, self.bytes()?, self.width, self.height, self.depth])
    }

    /// 面の全ての矩形。
    ///
    /// # 契約
    /// - 後: 左上が 0 で、右下が幅と高さ @test(sake::guests d3d8lock::the_default_host_matches_windows)
    #[must_use]
    pub const fn bounds(self) -> Rect<u32> {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    /// 一枚の画素の数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 幅と高さの積 @test(sake_d3d9_core::d3d8::image) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn pixels(self) -> Option<u32> {
        self.width.checked_mul(self.height)
    }

    /// 全ての画素の範囲。
    ///
    /// # 契約
    /// - 後: 全ての矩形の、0 から奥行まで @test(sake::guests d3d8reset::the_default_host_matches_windows)
    #[must_use]
    pub const fn area(self) -> Area {
        Area { rect: self.bounds(), front: 0, back: self.depth }
    }
}
