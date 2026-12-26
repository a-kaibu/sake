//! BMP と、BITMAPFILEHEADER の無い BMP (DIB)。
//!
//! 全部の画素がファイルにあるかを見る。ただし最後の行の 4 バイトへの詰め物は無くてよい。RLE の画素は見ない。画素の始まりの位置
//! (bfOffBits) は見ず、見出しとパレットの直後から数える。

use super::{FileFormat, Info, array, format};

/// BITMAPCOREHEADER の大きさ。
const CORE: u32 = 12;
/// 色の欄を持つ最も小さい見出し (BITMAPV2INFOHEADER)。
const MASKED: u32 = 52;
/// 色の欄にアルファのある最も小さい見出し (BITMAPV3INFOHEADER)。
const ALPHA_MASKED: u32 = 56;

/// BITMAPFILEHEADER のある BMP。
///
/// # 契約
/// - 拒む: bfSize がファイルより長いか、中の DIB が読めなければ `None`
/// - 後: DIB の情報 @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn file(data: &[u8]) -> Option<Info> {
    let size = u32::from_le_bytes(array(data, 2)?);
    if usize::try_from(size).ok()? > data.len() {
        return None;
    }
    let found = dib(data.get(14..)?)?;
    Some(Info { file: FileFormat::Bmp, ..found })
}

/// BITMAPFILEHEADER の無い BMP。
///
/// # 契約
/// - 拒む: [`dib`] と同じ
/// - 後: ファイルの形式は DIB @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn bare(data: &[u8]) -> Option<Info> {
    dib(data)
}

/// 見出しから読んだ画像の形。
struct Header {
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    used: u32,
}

fn header(data: &[u8], size: u32) -> Option<Header> {
    if size == CORE {
        let side = |at| Some(i16::from_le_bytes(array(data, at)?));
        let (planes, bits) = (u16::from_le_bytes(array(data, 8)?), u16::from_le_bytes(array(data, 10)?));
        let (width, height) = (u16::from_le_bytes(array(data, 4)?), side(6)?);
        return Some(Header { width: i32::from(width), height: i32::from(height), planes, bits, compression: 0, used: 0 });
    }
    let word = |at| Some(u32::from_le_bytes(array(data, at)?));
    Some(Header {
        width: i32::from_le_bytes(array(data, 4)?),
        height: i32::from_le_bytes(array(data, 8)?),
        planes: u16::from_le_bytes(array(data, 12)?),
        bits: u16::from_le_bytes(array(data, 14)?),
        compression: word(16)?,
        used: word(32)?,
    })
}

/// 色の欄 (赤・緑・青・アルファ) のある見出しの形式。表に無い欄は D3DFMT_A32B32G32R32F。
fn masked(data: &[u8], size: u32, bits: u16) -> Option<u32> {
    let mask = |at| Some(u32::from_le_bytes(array(data, at)?));
    let alpha = if size >= ALPHA_MASKED { mask(52)? } else { 0 };
    let found = match (bits, mask(40)?, mask(44)?, mask(48)?, alpha) {
        (24, ..) => format::R8G8B8,
        (16, 0xF800, 0x07E0, 0x001F, 0) => format::R5G6B5,
        (16, 0x7C00, 0x03E0, 0x001F, 0) => format::X1R5G5B5,
        (16, 0x7C00, 0x03E0, 0x001F, 0x8000) => format::A1R5G5B5,
        (16, 0x0F00, 0x00F0, 0x000F, 0xF000) => format::A4R4G4B4,
        (16, 0x0F00, 0x00F0, 0x000F, 0) => format::X4R4G4B4,
        (32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000) => format::A8R8G8B8,
        (32, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0) => format::X8R8G8B8,
        (32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000) => format::A8B8G8R8,
        (32, 0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0) => format::X8B8G8R8,
        _ => format::A32B32G32R32F,
    };
    Some(found)
}

/// `from` から `length` バイトの 32 bit の画素に、0 でないアルファがあるか。
///
/// 篩型で絞らない: 範囲はどの値でも (外は見ない)
fn alpha_used(data: &[u8], from: u64, length: u64) -> bool {
    let (Ok(from), Ok(length)) = (usize::try_from(from), usize::try_from(length)) else { return false };
    data.get(from..).is_some_and(|rest| rest.iter().take(length).skip(3).step_by(4).any(|&alpha| alpha != 0))
}

/// 見出しから始まる DIB。
///
/// # 契約
/// - 拒む: 見出しの大きさが 12 でも 40 以上でもない、面の数が 1 でない、色の数が扱えない、画素が足りなければ `None`
/// - 後: 幅はそのままの値、高さは絶対値 @test(sake::guests d3dximage::the_default_host_matches_windows) @test(bmp_needs_all_but_the_last_padding)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn dib(data: &[u8]) -> Option<Info> {
    let size = u32::from_le_bytes(array(data, 0)?);
    let length = usize::try_from(size).ok()?;
    if (size != CORE && size < 40) || length > data.len() {
        return None;
    }
    let Header { width, height, planes, bits, compression, used } = header(data, size)?;
    if planes != 1 || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let found = match compression {
        0 => match bits {
            16 => format::X1R5G5B5,
            24 => format::R8G8B8,
            32 => format::X8R8G8B8,
            _ => format::P8,
        },
        1 | 2 => format::P8,
        3 if size >= MASKED && bits > 8 => masked(data, size, bits)?,
        _ => return None,
    };
    // RLE の 24 ビットは、画素の形式はビット数で決まる。
    let found = if matches!(compression, 1 | 2) && bits == 24 { format::R8G8B8 } else { found };
    let colors = match (bits <= 8, size, used) {
        (false, ..) => 0,
        (true, CORE, _) | (true, _, 0) => 1u64.unbounded_shl(u32::from(bits)),
        (true, _, used) => u64::from(used),
    };
    let entry = if size == CORE { 3 } else { 4 };
    let line = u64::from(width.unsigned_abs()).saturating_mul(u64::from(bits));
    let stride = line.saturating_add(31).div_euclid(32).saturating_mul(4);
    let pixels = match u64::from(height.unsigned_abs()).checked_sub(1) {
        Some(above) if !matches!(compression, 1 | 2) => stride.saturating_mul(above).saturating_add(line.saturating_add(7).div_euclid(8)),
        _ => 0,
    };
    let need = u64::from(size).saturating_add(colors.saturating_mul(entry)).saturating_add(pixels);
    if need > u64::try_from(data.len()).ok()? {
        return None;
    }
    // 見出しに色の欄の無い 32 bit は、0 でないアルファがあればアルファのある形式。
    let found = if compression == 0 && bits == 32 && alpha_used(data, need.saturating_sub(pixels), pixels) { format::A8R8G8B8 } else { found };
    Some(Info::flat(width.cast_unsigned(), height.unsigned_abs(), found, FileFormat::Dib))
}
