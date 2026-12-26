//! DDS。画素の形式の欄から D3DFORMAT を決め、全部の段と面の画素があるかを見る。

use sake_num::{Absent, OrAbsent};

use super::{FileFormat, Info, Resource, array, format};

/// DDS_PIXELFORMAT の dwFlags。
const ALPHA: u32 = 0x2;
const FOURCC: u32 = 0x4;
const PALETTE: u32 = 0x20;
const RGB: u32 = 0x40;
const RGBA: u32 = 0x41;
const LUMINANCE: u32 = 0x2_0000;
const LUMINANCE_ALPHA: u32 = 0x2_0001;
const BUMP_LUMINANCE: u32 = 0x4_0000;
const BUMP: u32 = 0x8_0000;
/// DDSD_DEPTH。
const DEPTH: u32 = 0x80_0000;
/// DDSCAPS2_CUBEMAP と、6 面の旗。
const CUBE: u32 = 0x200;
const FACES: u32 = 0xFC00;

/// 画素の並び。
#[derive(Clone, Copy)]
enum Layout {
    /// 1 画素のビット数。
    Bits(u64),
    /// 4x4 の塊のバイト数。
    Blocks(u64),
    /// 横の 2 画素で 4 バイト。
    Pairs,
    /// 256 色のパレットと 1 バイトの番号。
    Indexed,
}

impl Layout {
    /// 一つの段の一枚のバイト数。
    fn slice(self, width: u64, height: u64) -> u64 {
        match self {
            Layout::Bits(bits) => width.saturating_mul(bits).saturating_add(7).div_euclid(8).saturating_mul(height),
            Layout::Blocks(bytes) => width.div_ceil(4).saturating_mul(height.div_ceil(4)).saturating_mul(bytes),
            Layout::Pairs => width.div_ceil(2).saturating_mul(4).saturating_mul(height),
            Layout::Indexed => width.saturating_mul(height),
        }
    }
}

/// FourCC の形式。
fn coded(code: u32) -> Option<(u32, Layout)> {
    let layout = match &code.to_le_bytes() {
        b"DXT1" => Layout::Blocks(8),
        b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5" => Layout::Blocks(16),
        b"RGBG" | b"GRGB" | b"YUY2" | b"UYVY" => Layout::Pairs,
        _ => {
            let bits = match code {
                format::R16F | format::CXV8U8 => 16,
                format::G16R16F | format::R32F => 32,
                format::A16B16G16R16 | format::Q16W16V16U16 | format::A16B16G16R16F | format::G32R32F => 64,
                format::A32B32G32R32F => 128,
                _ => return None,
            };
            Layout::Bits(bits)
        }
    };
    Some((code, layout))
}

/// 色の欄の形式。
fn masked(flags: u32, bits: u32, [r, g, b, a]: [u32; 4]) -> Option<(u32, Layout)> {
    let found = match (flags, bits) {
        (RGB, 32) => match (r, g, b) {
            (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) => format::X8R8G8B8,
            (0x0000_00FF, 0x0000_FF00, 0x00FF_0000) => format::X8B8G8R8,
            (0x0000_FFFF, 0xFFFF_0000, 0) => format::G16R16,
            _ => return None,
        },
        (RGB, 24) if (r, g, b) == (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) => format::R8G8B8,
        (RGB, 16) => match (r, g, b) {
            (0xF800, 0x07E0, 0x001F) => format::R5G6B5,
            (0x7C00, 0x03E0, 0x001F) => format::X1R5G5B5,
            (0x0F00, 0x00F0, 0x000F) => format::X4R4G4B4,
            _ => return None,
        },
        (RGB, 8) if (r, g, b) == (0xE0, 0x1C, 0x03) => format::R3G3B2,
        // d3dx は 10 ビットの 2 形式の欄を逆に読む。
        (RGBA, 32) => match (r, g, b, a) {
            (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000) => format::A8R8G8B8,
            (0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000) => format::A8B8G8R8,
            (0x3FF0_0000, 0x000F_FC00, 0x0000_03FF, 0xC000_0000) => format::A2B10G10R10,
            (0x0000_03FF, 0x000F_FC00, 0x3FF0_0000, 0xC000_0000) => format::A2R10G10B10,
            _ => return None,
        },
        (RGBA, 16) => match (r, g, b, a) {
            (0x7C00, 0x03E0, 0x001F, 0x8000) => format::A1R5G5B5,
            (0x0F00, 0x00F0, 0x000F, 0xF000) => format::A4R4G4B4,
            (0x00E0, 0x001C, 0x0003, 0xFF00) => format::A8R3G3B2,
            _ => return None,
        },
        (LUMINANCE, 8) if r == 0xFF => format::L8,
        (LUMINANCE, 16) if r == 0xFFFF => format::L16,
        (LUMINANCE_ALPHA, 16) if (r, a) == (0xFF, 0xFF00) => format::A8L8,
        (LUMINANCE_ALPHA, 8) if (r, a) == (0x0F, 0xF0) => format::A4L4,
        (ALPHA, 8) if a == 0xFF => format::A8,
        (BUMP, 16) if (r, g) == (0x00FF, 0xFF00) => format::V8U8,
        (BUMP, 32) => match (r, g, b, a) {
            (0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000) => format::Q8W8V8U8,
            (0x0000_FFFF, 0xFFFF_0000, 0, 0) => format::V16U16,
            _ => return None,
        },
        (BUMP_LUMINANCE, 16) if (r, g, b) == (0x001F, 0x03E0, 0xFC00) => format::L6V5U5,
        (BUMP_LUMINANCE, 32) if (r, g, b) == (0x0000_00FF, 0x0000_FF00, 0x00FF_0000) => format::X8L8V8U8,
        (PALETTE, 8) => return Some((format::P8, Layout::Indexed)),
        _ => return None,
    };
    Some((found, Layout::Bits(u64::from(bits))))
}

/// DDS。
///
/// # 契約
/// - 拒む: 画素の形式の欄の大きさが 32 でない、表に無い形式、面の揃わないキューブ、画素が足りなければ `None`
/// - 後: 見出しの大きさと段の数 (0 は 1) @test(sake::guests d3dximage::the_default_host_matches_windows) @test(dds_needs_every_level)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn read(data: &[u8]) -> Option<Info> {
    let word = |at| Some(u32::from_le_bytes(array(data, at)?));
    let (flags, height, width, depth, mips) = (word(8)?, word(12)?, word(16)?, word(24)?, word(28)?);
    if word(76)? != 32 {
        return None;
    }
    let (kinds, code, bits) = (word(80)?, word(84)?, word(88)?);
    let (found, layout) = if kinds & FOURCC != 0 { coded(code)? } else { masked(kinds, bits, [word(92)?, word(96)?, word(100)?, word(104)?])? };
    let caps = word(112)?;
    let (resource, faces) = if caps & CUBE != 0 {
        if caps & FACES != FACES {
            return None;
        }
        (Resource::Cube, 6)
    } else if flags & DEPTH != 0 {
        (Resource::Volume, 1)
    } else {
        (Resource::Texture, 1)
    };
    let depth = if resource == Resource::Volume { depth.max(1) } else { 1 };
    let mips = mips.max(1);
    let palette = if matches!(layout, Layout::Indexed) { 1024 } else { 0 };
    let mut need = 128u64.saturating_add(palette);
    let length = u64::try_from(data.len()).ok().absent(Absent::OutOfRange, u64::MAX);
    let side = |side: u32, level: u32| u64::from(side.unbounded_shr(level).max(side.min(1)));
    for level in 0..mips {
        let slice = layout.slice(side(width, level), side(height, level));
        need = need.saturating_add(slice.saturating_mul(side(depth, level)).saturating_mul(faces));
        // 画素の無い段 (幅か高さが 0) が続くと長さは増えないので、そこで終える。
        if need > length || slice == 0 {
            break;
        }
    }
    (need <= length).then_some(Info { width, height, depth, mips, format: found, resource, file: FileFormat::Dds })
}
