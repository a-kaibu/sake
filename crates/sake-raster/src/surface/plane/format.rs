//! 画素の形式と、色の欄。

use super::*;

/// 色として読まない画素の、メモリに置く並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Cell {
    /// 1 バイトに 8 画素。
    #[save(1)]
    Bits1,
    /// 1 バイトに 4 画素。
    #[save(2)]
    Bits2,
    /// 1 バイトに 2 画素。
    #[save(3)]
    Bits4,
    /// 1 画素に 1 バイト。
    #[save(4)]
    Bits8,
    /// 1 画素に 2 バイト。
    #[save(5)]
    Bits16,
    /// 1 画素に 3 バイト。
    #[save(6)]
    Bits24,
    /// 1 画素に 4 バイト。
    #[save(7)]
    Bits32,
    /// 横 2 画素に 4 バイト (YUY2・UYVY)。
    #[save(8)]
    Pair,
    /// 1 画素に 1 バイトの明るさの面と、その後ろに半分の大きさの色の面 (YV12・NV12)。
    #[save(9)]
    Planar,
    /// 4×4 画素に 8 バイト (DXT1)。
    #[save(10)]
    Block8,
    /// 4×4 画素に 16 バイト (DXT2 から DXT5)。
    #[save(11)]
    Block16,
}

/// 面の画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF (上の 8 ビットは色に使わない)。
    #[save(1)]
    Rgb32,
    /// 32 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF と、上の 8 ビットの α。
    #[save(2)]
    Argb32,
    /// 24 ビット、赤 0xFF0000・緑 0xFF00・青 0xFF。
    #[save(3)]
    Rgb24,
    /// 16 ビット、赤 0x7C00・緑 0x3E0・青 0x1F。
    #[save(4)]
    Rgb555,
    /// 16 ビット、赤 0xF800・緑 0x7E0・青 0x1F。
    #[save(5)]
    Rgb565,
    /// 16 ビット、[`Format::Rgb555`] の色と、一番上のビットの α。
    #[save(6)]
    Argb1555,
    /// 16 ビット、赤 0xF00・緑 0xF0・青 0xF と、上の 4 ビットの α。
    #[save(7)]
    Argb4444,
    /// 8 ビット、色表の番号。
    #[save(8)]
    Indexed8,
    /// 色として読まない画素。
    #[save(9)]
    Raw(#[save(1)] Cell),
}

/// 一続きに置かれる画素のまとまり: 幅・高さ (画素) とバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    /// 幅 (画素)。
    pub width: u32,
    /// 高さ (行)。
    pub height: u32,
    /// バイト数。
    pub bytes: u32,
}

impl Format {
    /// 色として読む形式の全て。
    pub const COLORS: [Format; 8] =
        [Format::Rgb32, Format::Argb32, Format::Rgb24, Format::Rgb555, Format::Rgb565, Format::Argb1555, Format::Argb4444, Format::Indexed8];

    /// 一続きに置かれる画素のまとまり。
    ///
    /// # 契約
    /// - 後: 32 ビットは 1×1 に 4 バイト、24 ビットは 3、16 ビットは 2、8 ビットは 1。並びは [`Cell`] の決めたまとまり @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn unit(self) -> Unit {
        let (width, height, bytes) = match self {
            Format::Rgb32 | Format::Argb32 | Format::Raw(Cell::Bits32) => (1, 1, 4),
            Format::Rgb24 | Format::Raw(Cell::Bits24) => (1, 1, 3),
            Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Raw(Cell::Bits16) => (1, 1, 2),
            Format::Indexed8 | Format::Raw(Cell::Bits8 | Cell::Planar) => (1, 1, 1),
            Format::Raw(Cell::Bits4) => (2, 1, 1),
            Format::Raw(Cell::Bits2) => (4, 1, 1),
            Format::Raw(Cell::Bits1) => (8, 1, 1),
            Format::Raw(Cell::Pair) => (2, 1, 4),
            Format::Raw(Cell::Block8) => (4, 4, 8),
            Format::Raw(Cell::Block16) => (4, 4, 16),
        };
        Unit { width, height, bytes }
    }

    /// まとまり一つのバイト数 ([`Format::is_flat`] なら一画素のバイト数)。
    ///
    /// # 契約
    /// - 後: [`Format::unit`] のバイト数 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.unit().bytes
    }

    /// 画素の一行が占めるバイト数 (行の幅へ揃える前)。
    ///
    /// # 契約
    /// - 後: `width` 画素を覆うまとまりのバイト数 @test(sake::guests ddformat::the_default_host_matches_windows)
    #[must_use]
    pub const fn row(self, width: u32) -> Option<u32> {
        let unit = self.unit();
        width.div_ceil(unit.width).checked_mul(unit.bytes)
    }

    /// `height` 画素の高さの面のメモリの行の数。
    ///
    /// # 契約
    /// - 後: `height` を覆うまとまりの行の数。YV12・NV12 は色の面の半分の行を足す @test(sake::guests ddformat::the_default_host_matches_windows)
    #[must_use]
    pub const fn rows(self, height: u32) -> Option<u32> {
        let rows = height.div_ceil(self.unit().height);
        match self {
            Format::Raw(Cell::Planar) => rows.checked_add(rows.div_ceil(2)),
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => Some(rows),
        }
    }

    /// 画素ごとに決まったバイト数で置かれるか。
    ///
    /// # 契約
    /// - 後: まとまりが 1×1 の画素で、後ろに別の面の無い形式だけ真 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn is_flat(self) -> bool {
        let Unit { width, height, bytes: _ } = self.unit();
        width == 1 && height == 1 && !matches!(self, Format::Raw(Cell::Planar))
    }

    /// 生の画素の値のうち、メモリに書くビット。
    ///
    /// # 契約
    /// - 後: 一画素のバイト数だけの下のビット @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self.unit().bytes {
            1 => 0xFF,
            2 => 0xFFFF,
            3 => 0x00FF_FFFF,
            _ => 0xFFFF_FFFF,
        }
    }

    /// 色のキー `low` のうち画素と比べる値。
    ///
    /// 実機: 画素に収まらないビットは落とし、32 ビットの面は上の 8 ビットも比べる (kikizake ddraw の key)。
    ///
    /// # 契約
    /// - 後: 画素のバイトに入るビットだけの値。もう一度掛けても変わらない @kani(ddraw_keys_fit_the_pixel)
    #[must_use]
    pub const fn keyed(self, low: u32) -> u32 {
        low & self.mask()
    }

    /// GDI と描画が読む色マスク。色表の番号と、GDI の描かない画素なら `None`。
    ///
    /// # 契約
    /// - 拒む: 8 ビットの索引と A4R4G4B4 と [`Format::Raw`] なら `None` @test(planes_address_each_pixel_once)
    /// - 後: 32 ビットと 24 ビットは 8-8-8、16 ビットは 5-5-5 か 5-6-5 @test(planes_address_each_pixel_once)
    #[must_use]
    pub const fn masks(self) -> Option<Masks> {
        match self {
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 => Some(Masks::RGB888),
            Format::Rgb555 | Format::Argb1555 => Some(Masks::RGB555),
            Format::Rgb565 => Some(Masks::RGB565),
            Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => None,
        }
    }
}
