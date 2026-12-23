//! 作れる画素の形式の表と、記述の形式との照合。規則は Windows 実機の出力 (guest/ddformat.golden) で確かめる。

use super::desc::{FORMAT_LEN, PixelFormat};
use super::plane::{Cell, Format};
use crate::win::pixels::Masks;

pub(super) const DDPF_RGB: u32 = 0x40;
const DDPF_ALPHA: u32 = 0x2;
pub(super) const DDPF_FOURCC: u32 = 0x4;
/// ビデオメモリの行の幅の単位。
pub(super) const VIDEO_ALIGN: u32 = 128;

/// 画素の形式を作れる場所と種類。
#[derive(Clone, Copy)]
pub(super) struct Offers {
    /// システムメモリの DDSCAPS_OFFSCREENPLAIN。
    pub(super) plain: bool,
    /// システムメモリの DDSCAPS_TEXTURE。
    pub(super) texture: bool,
    /// ビデオメモリの DDSCAPS_OFFSCREENPLAIN の行の幅の単位。
    pub(super) video_plain: Option<u32>,
    /// ビデオメモリの DDSCAPS_TEXTURE。
    pub(super) video_texture: bool,
    /// ビデオメモリの DDSCAPS_3DDEVICE。
    pub(super) target: bool,
}

/// 画素の形式一つ。
#[derive(Clone, Copy)]
pub(super) struct Known {
    /// DDPF_* の旗。
    flags: u32,
    four_cc: u32,
    bits: u32,
    masks: [u32; 4],
    /// 画素のメモリに置く形式。
    pub(super) format: Format,
    pub(super) offers: Offers,
}

const NOWHERE: Offers = Offers { plain: false, texture: false, video_plain: None, video_texture: false, target: false };
/// システムメモリのテクスチャだけ。
const TEXTURE: Offers = Offers { texture: true, ..NOWHERE };
/// システムメモリのどの種類でも。
const SYSTEM: Offers = Offers { plain: true, ..TEXTURE };
/// どちらの場所のテクスチャでも。
const TEXTURES: Offers = Offers { video_texture: true, ..TEXTURE };
/// 描画先のほかはどれでも。
const MOST: Offers = Offers { video_plain: Some(VIDEO_ALIGN), video_texture: true, ..SYSTEM };
/// どれでも。
const ALL: Offers = Offers { target: true, ..MOST };

/// 赤・緑・青・α のマスク。
///
/// # 契約
/// - 後: `masks` の三つの語と `alpha`
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(Masks, u32) -> [u32; 4])]
pub(super) const fn colors(masks: Masks, alpha: u32) -> [u32; 4] {
    let [red, green, blue] = masks.words();
    [red, green, blue, alpha]
}

/// RGB (色表・明るさ・傾きを含む) の形式の行。
///
/// # 契約
/// - 後: FourCC の無い、渡した値の行
///
/// 篩型で絞らない: 語はどの値でも (置くだけ)
#[flux_rs::spec(fn(u32, u32, [u32; 4], Format, Offers) -> Known)]
const fn plain(flags: u32, bits: u32, masks: [u32; 4], format: Format, offers: Offers) -> Known {
    Known { flags, four_cc: 0, bits, masks, format, offers }
}

/// FourCC の形式の行。
///
/// # 契約
/// - 後: ビット数とマスクが 0 の、渡した FourCC の行
///
/// 篩型で絞らない: 語はどの値でも (置くだけ)
#[flux_rs::spec(fn([u8; 4], Cell, Offers) -> Known)]
const fn four(name: [u8; 4], cell: Cell, offers: Offers) -> Known {
    Known { flags: DDPF_FOURCC, four_cc: u32::from_le_bytes(name), bits: 0, masks: [0; 4], format: Format::Raw(cell), offers }
}

/// 作れる画素の形式の全て (実機: guest/ddformat.golden)。
const KNOWN: [Known; 34] = [
    plain(0x40, 16, colors(Masks::RGB565, 0), Format::Rgb565, ALL),
    plain(0x40, 16, colors(Masks::RGB555, 0), Format::Rgb555, ALL),
    plain(0x41, 16, colors(Masks::RGB555, 0x8000), Format::Argb1555, MOST),
    plain(0x41, 16, [0xf00, 0xf0, 0xf, 0xf000], Format::Argb4444, MOST),
    plain(0x40, 16, [0xf00, 0xf0, 0xf, 0], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0x40, 24, colors(Masks::RGB888, 0), Format::Rgb24, SYSTEM),
    plain(0x40, 24, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits24), SYSTEM),
    plain(0x40, 32, colors(Masks::RGB888, 0), Format::Rgb32, ALL),
    plain(0x40, 32, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits32), SYSTEM),
    plain(0x41, 32, colors(Masks::RGB888, 0xff00_0000), Format::Argb32, ALL),
    plain(0x41, 32, [0xff, 0xff00, 0xff_0000, 0xff00_0000], Format::Raw(Cell::Bits32), SYSTEM),
    plain(0x8041, 32, colors(Masks::RGB888, 0xff00_0000), Format::Raw(Cell::Bits32), Offers { plain: true, ..NOWHERE }),
    plain(0x40, 8, [0xe0, 0x1c, 0x3, 0], Format::Raw(Cell::Bits8), TEXTURE),
    plain(0x41, 16, [0xe0, 0x1c, 0x3, 0xff00], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0x60, 8, [0; 4], Format::Indexed8, Offers { video_plain: Some(VIDEO_ALIGN), ..SYSTEM }),
    plain(0x61, 16, [0, 0, 0, 0xff00], Format::Raw(Cell::Bits16), Offers { video_plain: Some(256), ..TEXTURE }),
    plain(0x48, 4, [0; 4], Format::Raw(Cell::Bits4), SYSTEM),
    plain(0x1040, 2, [0; 4], Format::Raw(Cell::Bits2), SYSTEM),
    plain(0x840, 1, [0; 4], Format::Raw(Cell::Bits1), SYSTEM),
    plain(0x2, 8, [0; 4], Format::Raw(Cell::Bits8), Offers { target: true, ..TEXTURES }),
    plain(0x2_0000, 8, [0xff, 0, 0, 0], Format::Raw(Cell::Bits8), Offers { target: true, ..TEXTURES }),
    plain(0x2_0001, 16, [0xff, 0, 0, 0xff00], Format::Raw(Cell::Bits16), TEXTURES),
    plain(0x2_0001, 8, [0xf, 0, 0, 0xf0], Format::Raw(Cell::Bits8), TEXTURE),
    plain(0x8_0000, 16, [0xff, 0xff00, 0, 0], Format::Raw(Cell::Bits16), TEXTURES),
    plain(0xc_0000, 16, [0x1f, 0x1f << 5, 0xfc00, 0], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0xc_0000, 32, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits32), TEXTURES),
    four(*b"DXT1", Cell::Block8, TEXTURES),
    four(*b"DXT2", Cell::Block16, TEXTURES),
    four(*b"DXT3", Cell::Block16, TEXTURES),
    four(*b"DXT4", Cell::Block16, TEXTURES),
    four(*b"DXT5", Cell::Block16, TEXTURES),
    four(*b"YUY2", Cell::Pair, Offers { video_plain: Some(256), ..TEXTURE }),
    four(*b"UYVY", Cell::Pair, Offers { video_plain: Some(256), ..TEXTURE }),
    // 縦が半分の色の面を後ろに持つ形式は、ビデオメモリにだけある。
    four(*b"YV12", Cell::Planar, Offers { video_plain: Some(512), ..NOWHERE }),
];
/// NV12 の行 (YV12 と行の幅の単位だけが違う)。
const NV12: Known = four(*b"NV12", Cell::Planar, Offers { video_plain: Some(256), ..NOWHERE });

/// 形式を指定しない面の形式 (表示の形式)。
pub(super) const DISPLAY: PixelFormat = PixelFormat { size: FORMAT_LEN, flags: DDPF_RGB, four_cc: 0, bits: 32, masks: colors(Masks::RGB888, 0) };

/// 記述の求める画素の形式。
///
/// 実機: DDPF_FOURCC ならビット数とマスクを、ほかなら FourCC を読まない。DDPF_RGB だけか DDPF_ALPHA だけの形式の α のマスクも読まない。
///
/// # 契約
/// - 拒む: どの行とも違えば `None`
/// - 後: 同じ形式の行 @test(sake::guests ddformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&PixelFormat) -> Option<Known>)]
pub(super) fn known(asked: &PixelFormat) -> Option<Known> {
    let PixelFormat { size: _, flags, four_cc, bits, masks: [red, green, blue, alpha] } = *asked;
    let coded = flags & DDPF_FOURCC != 0;
    let alpha = if flags & !DDPF_RGB == 0 || flags == DDPF_ALPHA { 0 } else { alpha };
    let key = if coded { (flags, four_cc, 0, [red, green, blue, alpha]) } else { (flags, 0, bits, [red, green, blue, alpha]) };
    KNOWN.into_iter().chain([NV12]).find(|row| (row.flags, row.four_cc, row.bits, row.masks) == key)
}
