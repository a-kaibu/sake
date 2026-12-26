//! ファイルと流れから読む絵の、画素の形式・パレット・旗・画素の並び (guest/gdipload.golden)。
//!
//! 絵の読みは WIC と同じ [`sake_image::file::File`]。GDI+ はそれを、入れ物ごとの決まりで持ち直す。測っていない作りは [`Refusal::Unmeasured`]。

use sake_num::{Absent, OrAbsent as _};
use sake_image::{Container, Depth, File, Format, Picture, Size, Unread};

/// 画像の旗: 読むだけで、画素の大きさを持つ。
const BASE: u32 = 0x0001_2000;
/// 画像の旗: ファイルに解像度がある。
const REAL_DPI: u32 = 0x1000;
/// 画像の旗: 色の空間が灰色。
const GRAY_SPACE: u32 = 0x40;
/// 画像の旗: 色の空間が RGB。
const RGB_SPACE: u32 = 0x10;
/// 画像の旗: 透明度がある。
const HAS_ALPHA: u32 = 0x2;
/// パレットの旗: 透明度がある。
const PALETTE_ALPHA: u32 = 1;
/// パレットの旗: 灰色。
const PALETTE_GRAY: u32 = 2;

/// 持ち直した画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 1 ビットの索引。
    Index1,
    /// 4 ビットの索引。
    Index4,
    /// 8 ビットの索引。
    Index8,
    /// 24 ビットの青・緑・赤。
    Rgb24,
    /// 32 ビットで透明度の無い。
    Rgb32,
    /// 32 ビットで透明度のある。
    Argb32,
}

impl Shape {
    /// 画素のビット数。
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Shape::Index1 => 1,
            Shape::Index4 => 4,
            Shape::Index8 => 8,
            Shape::Rgb24 => 24,
            Shape::Rgb32 | Shape::Argb32 => 32,
        }
    }
}

/// 読めない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Windows も読めない (InvalidParameter)。
    Invalid,
    /// Windows の答えを測っていない作り。
    Unmeasured,
}

/// 読んだ絵。
#[derive(Debug, PartialEq, Eq)]
pub struct Loaded {
    /// 画素の形式。
    pub shape: Shape,
    /// 幅と高さ。
    pub size: (u32, u32),
    /// パレットの旗と色。索引でない形式は持たない。
    pub palette: (u32, Vec<u32>),
    /// `GdipGetImageFlags` の答え。
    pub flags: u32,
    /// 読んだ後、絵が流れに持ち続ける参照の数。
    pub holds: u32,
    /// 読んだ後の流れの位置が、見出しの終わりか (他は終わり)。
    pub header_only: Option<u64>,
    /// 上の行から順の、詰めた画素。
    pub rows: Vec<Vec<u8>>,
}

/// 流れの初めのバイトが PNG の署名か (読めないときの流れの位置が終わりになる)。
#[must_use]
pub fn png_signature(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// PNG の塊 `name` の中身 (画素の塊より前だけを探す)。
fn chunk(data: &[u8], name: [u8; 4]) -> Option<&[u8]> {
    let mut rest = data.get(8..)?;
    loop {
        let length = usize::try_from(u32::from_be_bytes(*rest.first_chunk()?)).ok()?;
        let kind = rest.get(4..8)?;
        if kind == b"IDAT" {
            return None;
        }
        let body = rest.get(8..8_usize.checked_add(length)?)?;
        if kind == name.as_slice() {
            return Some(body);
        }
        rest = rest.get(length.checked_add(12)?..)?;
    }
}

/// JPEG の区画の印 `marker` の中身 (画素の始まりより前だけを探す)。
fn segments(data: &[u8], marker: u8) -> impl Iterator<Item = &[u8]> {
    let mut rest = data.get(2..).absent_default(Absent::PastEnd);
    std::iter::from_fn(move || {
        loop {
            let [0xff, kind, high, low] = *rest.first_chunk::<4>()? else { return None };
            if kind == 0xda {
                return None;
            }
            let length = usize::from(u16::from_be_bytes([high, low]));
            let body = rest.get(4..2_usize.checked_add(length)?)?;
            rest = rest.get(2_usize.checked_add(length)?..)?;
            if kind == marker {
                return Some(body);
            }
        }
    })
}

/// Exif の先頭の IFD に解像度のタグ (XResolution) があるか。
fn exif_resolution(body: &[u8]) -> bool {
    let Some(tiff) = body.strip_prefix(b"Exif\0\0") else { return false };
    let big = tiff.starts_with(b"MM");
    let word = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) });
    let long = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) });
    let Some(start) = long(4).and_then(|at| usize::try_from(at).ok()) else { return false };
    (0..word(start).map(usize::from).absent(Absent::PastEnd, 0)).any(|entry| word(start.saturating_add(2).saturating_add(entry.saturating_mul(12))) == Some(0x011a))
}

/// ファイルに解像度があるか。
fn has_resolution(container: Container, data: &[u8]) -> Result<bool, Refusal> {
    Ok(match container {
        Container::Gif => true,
        Container::Bmp => {
            let header = u32::from_le_bytes(*data.get(14..).and_then(|rest| rest.first_chunk()).ok_or(Refusal::Invalid)?);
            header >= 40 && data.get(38..46).is_some_and(|ppm| ppm.chunks(4).all(|word| word.iter().any(|&byte| byte != 0)))
        }
        Container::Png => chunk(data, *b"pHYs").is_some_and(|body| body.get(8) == Some(&1) && body.get(..8).is_some_and(|words| words.chunks(4).all(|word| word.iter().any(|&byte| byte != 0)))),
        Container::Jpeg => {
            if segments(data, 0xe1).any(exif_resolution) {
                return Err(Refusal::Unmeasured);
            }
            segments(data, 0xe0).any(|body| body.starts_with(b"JFIF\0") && body.get(7).is_some_and(|&unit| unit != 0))
        }
    })
}

/// 行の写し。
fn copy(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(row.len());
    out.extend_from_slice(row);
    out
}

/// 上の行から順の、1 行ずつ `shape` に直した画素。
fn rows(picture: &Picture, convert: impl Fn(&[u8]) -> Vec<u8>) -> Result<Vec<Vec<u8>>, Refusal> {
    let pixels = picture.pixels.as_ref().map_err(|_| Refusal::Unmeasured)?;
    let Size { height, .. } = picture.size;
    Ok((0..height).map(|y| convert(pixels.row(y))).collect())
}

/// 16 ビットの 5 ビットの色を 8 ビットに広げる。
const fn five(value: u16) -> u8 {
    let [value, _] = (value & 0x1f).to_le_bytes();
    (value << 3) | (value >> 2)
}

/// 6 ビットの色を 8 ビットに広げる。
const fn six(value: u16) -> u8 {
    let [value, _] = (value & 0x3f).to_le_bytes();
    (value << 2) | (value >> 4)
}

/// 色の番目を詰めた行の、左から `width` 個の番目。
fn indices(row: &[u8], depth: Depth, width: u32) -> impl Iterator<Item = u8> + '_ {
    let bits = depth.bits();
    let per = 8_u8.checked_div(bits).absent(Absent::DividedByZero, 1);
    row.iter().flat_map(move |&byte| (0..per).map(move |x| byte.wrapping_shr(u32::from(per.wrapping_sub(x).wrapping_sub(1).wrapping_mul(bits))) & depth.mask())).zip(0..width).map(|(index, _)| index)
}

/// 索引の行を、`colors` の色の 32 ビットの行にする。
fn expanded(row: &[u8], depth: Depth, width: u32, colors: &[u32]) -> Vec<u8> {
    indices(row, depth, width).flat_map(|index| colors.get(usize::from(index)).copied().absent(Absent::PastEnd, 0xff00_0000).to_le_bytes()).collect()
}

/// 形式と画素の行。
struct Kept {
    shape: Shape,
    palette: (u32, Vec<u32>),
    rows: Vec<Vec<u8>>,
}

impl Kept {
    const fn direct(shape: Shape, rows: Vec<Vec<u8>>) -> Kept {
        Kept { shape, palette: (0, Vec::new()), rows }
    }
}

/// 灰色の行を、明るさを `scale` 倍した不透明な 32 ビットの行にする。
fn grays(row: &[u8], depth: Depth, width: u32) -> Vec<u8> {
    let scale = u8::MAX.checked_div(depth.mask()).absent(Absent::DividedByZero, 1);
    indices(row, depth, width).flat_map(|level| {
        let gray = level.wrapping_mul(scale);
        [gray, gray, gray, 0xff]
    }).collect()
}

/// 索引の絵を持ち直す。`argb` なら色を引いた 32 ビット。
fn indexed(picture: &Picture, depth: Depth, argb: bool) -> Result<Kept, Refusal> {
    let colors = picture.palette.as_ref().ok_or(Refusal::Unmeasured)?.colors();
    let width = picture.size.width;
    if argb || depth == Depth::Two {
        return Ok(Kept::direct(Shape::Argb32, rows(picture, |row| expanded(row, depth, width, colors))?));
    }
    let shape = match depth {
        Depth::One => Shape::Index1,
        Depth::Four => Shape::Index4,
        Depth::Eight | Depth::Two => Shape::Index8,
    };
    Ok(Kept { shape, palette: (0, colors.to_vec()), rows: rows(picture, copy)? })
}

/// PNG の絵を持ち直す。
fn png(picture: &Picture, data: &[u8]) -> Result<Kept, Refusal> {
    let color = *data.get(25).ok_or(Refusal::Invalid)?;
    let transparent = chunk(data, *b"tRNS").is_some();
    let width = picture.size.width;
    let gray = color == 0 && !transparent;
    match picture.format {
        Format::BlackWhite => Ok(Kept { shape: Shape::Index1, palette: (0, vec![0xff00_0000, 0xffff_ffff]), rows: rows(picture, copy)? }),
        Format::Gray2 => Ok(Kept::direct(Shape::Argb32, rows(picture, |row| grays(row, Depth::Two, width))?)),
        Format::Gray4 => Ok(Kept::direct(Shape::Argb32, rows(picture, |row| grays(row, Depth::Four, width))?)),
        Format::Gray8 if gray => Ok(Kept::direct(Shape::Argb32, rows(picture, |row| grays(row, Depth::Eight, width))?)),
        // 16 ビットの灰色 (Gray16) は、8 ビットへの丸め方を測りきれていない。
        Format::Index(index) if gray || color == 3 => indexed(picture, index, transparent),
        Format::Index(index) => indexed(picture, index, true),
        Format::Bgr24 => Ok(Kept::direct(Shape::Rgb24, rows(picture, copy)?)),
        Format::Bgra32 => Ok(Kept::direct(Shape::Argb32, rows(picture, copy)?)),
        Format::Rgb48 => Ok(Kept::direct(Shape::Argb32, rows(picture, |row| row.as_chunks::<6>().0.iter().flat_map(|pixel| [pixel.get(5), pixel.get(3), pixel.get(1)].map(|byte| byte.copied().absent(Absent::PastEnd, 0)).into_iter().chain([0xff])).collect())?)),
        Format::Rgba64 => Ok(Kept::direct(Shape::Argb32, rows(picture, |row| row.as_chunks::<8>().0.iter().flat_map(|pixel| [5, 3, 1, 7].map(|at| pixel.get(at).copied().absent(Absent::PastEnd, 0))).collect())?)),
        Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb24 | Format::Bgr32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Cmyk32 | Format::Alpha8 => Err(Refusal::Unmeasured),
    }
}

/// BMP の絵を持ち直す。
fn bmp(picture: &Picture) -> Result<Kept, Refusal> {
    match picture.format {
        Format::Index(depth) => indexed(picture, depth, false),
        Format::Bgr24 => Ok(Kept::direct(Shape::Rgb24, rows(picture, copy)?)),
        Format::Bgr32 => Ok(Kept::direct(Shape::Rgb32, rows(picture, copy)?)),
        Format::Bgra32 => Ok(Kept::direct(Shape::Argb32, rows(picture, copy)?)),
        Format::Bgr555 => Ok(Kept::direct(Shape::Rgb32, rows(picture, |row| row.as_chunks::<2>().0.iter().flat_map(|&pixel| {
            let word = u16::from_le_bytes(pixel);
            [five(word), five(word >> 5), five(word >> 10), 0xff]
        }).collect())?)),
        Format::Bgr565 => Ok(Kept::direct(Shape::Rgb32, rows(picture, |row| row.as_chunks::<2>().0.iter().flat_map(|&pixel| {
            let word = u16::from_le_bytes(pixel);
            [five(word), six(word >> 5), five(word >> 11), 0xff]
        }).collect())?)),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Rgb24 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 => Err(Refusal::Unmeasured),
    }
}

/// JPEG の絵を持ち直す。
fn jpeg(picture: &Picture) -> Result<Kept, Refusal> {
    match picture.format {
        Format::Bgr24 => Ok(Kept::direct(Shape::Rgb24, rows(picture, copy)?)),
        Format::Gray8 => {
            let colors = (0..=u8::MAX).map(|level| u32::from_le_bytes([level, level, level, 0xff])).collect();
            Ok(Kept { shape: Shape::Index8, palette: (PALETTE_GRAY, colors), rows: rows(picture, copy)? })
        }
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 | Format::Index(_) => Err(Refusal::Unmeasured),
    }
}

/// GIF の絵を持ち直す。絵が一つなら 8 ビットの索引で、複数なら最初の絵を画面に重ねた 32 ビット。
fn gif(file: &File, data: &[u8]) -> Result<Kept, Refusal> {
    let picture = file.pictures.first().ok_or(Refusal::Invalid)?;
    let screen = *data.get(6..).and_then(|rest| rest.first_chunk::<4>()).ok_or(Refusal::Invalid)?;
    let screen = (u32::from(u16::from_le_bytes([screen[0], screen[1]])), u32::from(u16::from_le_bytes([screen[2], screen[3]])));
    let Format::Index(depth) = picture.format else { return Err(Refusal::Unmeasured) };
    if (picture.size.width, picture.size.height) != screen {
        return Err(Refusal::Unmeasured);
    }
    if file.pictures.len() > 1 {
        return indexed(picture, depth, true);
    }
    let colors = picture.palette.as_ref().ok_or(Refusal::Unmeasured)?.colors();
    let flags = if colors.iter().any(|color| color >> 24 != 0xff) { PALETTE_ALPHA } else { 0 };
    let width = picture.size.width;
    let rows = rows(picture, |row| indices(row, depth, width).collect())?;
    Ok(Kept { shape: Shape::Index8, palette: (flags, colors.to_vec()), rows })
}

/// ファイル `data` を GDI+ の持ち方で読む。
///
/// # 契約
/// - 拒む: Windows も読めないファイルは `Invalid`、測っていない作りは `Unmeasured` @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 後: 画素の形式・パレット・旗と画素 @test(sake::guests gdipload::the_default_host_matches_windows)
pub fn load(data: &[u8]) -> Result<Loaded, Refusal> {
    // 画素の始まりより前で終わる BMP は、Windows も読めない。
    let offset = data.strip_prefix(b"BM").and_then(|rest| rest.get(8..)).and_then(|rest| rest.first_chunk()).map(|&bytes| u32::from_le_bytes(bytes));
    if offset.is_some_and(|offset| usize::try_from(offset).is_ok_and(|offset| data.len() < offset)) {
        return Err(Refusal::Invalid);
    }
    let file = File::read(data).map_err(|unread| match unread {
        Unread::Fault(_) => Refusal::Invalid,
        Unread::Unmeasured => Refusal::Unmeasured,
    })?;
    let picture = file.pictures.first().ok_or(Refusal::Invalid)?;
    let container = file.container;
    if matches!(container, Container::Bmp | Container::Jpeg) && picture.pixels.is_err() {
        return Err(Refusal::Invalid);
    }
    let Kept { shape, palette, rows } = match container {
        Container::Png => png(picture, data)?,
        Container::Bmp => bmp(picture)?,
        Container::Jpeg => jpeg(picture)?,
        Container::Gif => gif(&file, data)?,
    };
    let alpha = match shape {
        Shape::Argb32 if container == Container::Gif => palette_has_alpha(picture),
        Shape::Argb32 => true,
        Shape::Index1 | Shape::Index4 | Shape::Index8 | Shape::Rgb24 | Shape::Rgb32 => palette.0 & PALETTE_ALPHA != 0,
    };
    let gray_space = match container {
        // 透明度の無い灰色の PNG のうち 32 ビットで持つ物と、灰色の JPEG。
        Container::Png => shape == Shape::Argb32 && data.get(25) == Some(&0) && chunk(data, *b"tRNS").is_none(),
        Container::Jpeg => picture.format == Format::Gray8,
        Container::Bmp | Container::Gif => false,
    };
    let space = if gray_space { GRAY_SPACE } else { RGB_SPACE };
    let alpha_flag = if alpha { HAS_ALPHA } else { 0 };
    let dpi = if has_resolution(container, data)? { REAL_DPI } else { 0 };
    let header_only = if container == Container::Bmp { file.rest } else { None };
    let holds = if container == Container::Png { 2 } else { 3 };
    Ok(Loaded { shape, size: (picture.size.width, picture.size.height), palette, flags: BASE | space | alpha_flag | dpi, holds, header_only, rows })
}

/// 絵のパレットに透明な色があるか。
fn palette_has_alpha(picture: &Picture) -> bool {
    picture.palette.as_ref().is_some_and(|palette| palette.colors().iter().any(|color| color >> 24 != 0xff))
}

#[cfg(test)]
mod tests;
