//! 違う画素の形式の間の転送の、片側の面。

use sake_raster::surface::plane::{Cell, Format};

use super::{Cloth, DDPF_RGB, DDPF_SMALL_PALETTES, DDPF_ZBUFFER};
use crate::creation::{DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY};
use crate::surface::Surface;
use crate::wire::PixelFormat;

/// 表示装置の読む、RGB でない形式の旗・ビット数・マスク: α だけ・明るさ・明るさと α・傾き・傾きと明るさ。
pub const SAMPLED: [(u32, u32, [u32; 4]); 5] = [
    (0x2, 8, [0; 4]),
    (0x2_0000, 8, [0xff, 0, 0, 0]),
    (0x2_0001, 16, [0xff, 0, 0, 0xff00]),
    (0x8_0000, 16, [0xff, 0xff00, 0, 0]),
    (0xc_0000, 32, [0xff, 0xff00, 0xff_0000, 0]),
];

/// 転送の片側の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// 記述の画素の形式。
    pub described: PixelFormat,
    /// 画素の形式。
    pub format: Format,
    /// ビデオメモリにあるか。
    pub video: bool,
    /// テクスチャか。
    pub texture: bool,
}

impl Side {
    /// 面 `surface` の、転送から見たところ。
    #[must_use]
    pub const fn of(surface: &Surface) -> Side {
        Side { described: surface.described, format: surface.format(), video: surface.is(DDSCAPS_VIDEOMEMORY), texture: surface.is(DDSCAPS_TEXTURE) }
    }

    /// 表示装置が画素を読む形式か。置き場所をまたぐ転送は、そうでない形式の画素を写さない。
    ///
    /// # 契約
    /// - 後: 名のある RGB と 8 ビットの色表と、[`SAMPLED`] の形式なら真 @test(sake::guests ddacross::the_default_host_matches_windows)
    #[must_use]
    pub fn sampled(&self) -> bool {
        match self.format {
            Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 => true,
            Format::Rgb24 | Format::Raw(Cell::Pair | Cell::Planar | Cell::Block8 | Cell::Block16) => false,
            Format::Raw(Cell::Bits1 | Cell::Bits2 | Cell::Bits4 | Cell::Bits8 | Cell::Bits16 | Cell::Bits24 | Cell::Bits32) => {
                let PixelFormat { flags, bits, masks, .. } = self.described;
                SAMPLED.contains(&(flags, bits, masks))
            }
        }
    }

    /// 画素の種類。
    ///
    /// # 契約
    /// - 後: まとまりの形か、記述の旗で決まる種類 @test(sake::guests ddblocks::the_default_host_matches_windows)
    #[must_use]
    pub const fn cloth(&self) -> Cloth {
        let flags = self.described.flags;
        match self.format {
            Format::Raw(Cell::Pair) => Cloth::Pair,
            Format::Raw(Cell::Planar) => Cloth::Planar,
            Format::Raw(Cell::Block8 | Cell::Block16) => Cloth::Block,
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 => Cloth::Color,
            Format::Raw(Cell::Bits1 | Cell::Bits2 | Cell::Bits4 | Cell::Bits8 | Cell::Bits16 | Cell::Bits24 | Cell::Bits32) => {
                if flags & DDPF_ZBUFFER != 0 {
                    Cloth::Depth
                } else if flags & DDPF_RGB != 0 && flags & DDPF_SMALL_PALETTES == 0 {
                    Cloth::Color
                } else {
                    Cloth::Loose
                }
            }
        }
    }
}

#[cfg(kani)]
impl Side {
    /// 任意の置き場所の、色の形式と、深度・明るさ・YUV・DXT の面。
    pub fn any() -> Side {
        let which: usize = kani::any();
        let plain = PixelFormat { size: 32, flags: DDPF_RGB, four_cc: 0, bits: 0, masks: [0; 4] };
        let (flags, format) = match which {
            0 => (DDPF_ZBUFFER, Format::Raw(Cell::Bits16)),
            1 => (0x2, Format::Raw(Cell::Bits8)),
            2 => (0x4, Format::Raw(Cell::Pair)),
            3 => (0x4, Format::Raw(Cell::Planar)),
            4 => (0x4, Format::Raw(Cell::Block8)),
            _ => {
                let color: usize = kani::any();
                kani::assume(color < Format::COLORS.len());
                (DDPF_RGB, Format::COLORS[color])
            }
        };
        Side { described: PixelFormat { flags, bits: if which == 1 { 8 } else { 0 }, ..plain }, format, video: kani::any(), texture: kani::any() }
    }
}
