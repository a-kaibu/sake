//! ファイルと流れから読む絵の、画素の形式・パレット・旗・画素の並び (guest/gdipload.golden)。
//!
//! 絵の読みは WIC と同じ [`sake_image::file::File`]。GDI+ はそれを、入れ物ごとの決まりで持ち直す。測っていない作りは [`Refusal::Unmeasured`]。

use sake_num::{Absent, OrAbsent as _};
use sake_image::{Container, Depth, File, Format, Picture, Size, Unread};
use sake_save::Save;

use crate::pixel::palette::Palette;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Loaded {
    /// 画素の形式。
    pub shape: Shape,
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// パレット。索引でない形式は持たない。
    pub palette: Palette,
    /// `GdipGetImageFlags` の答え。
    pub flags: u32,
    /// 読んだ後、絵が流れに持ち続ける参照の数。
    pub holds: u32,
    /// 読んだ後の流れの位置が、見出しの終わりか (他は終わり)。
    pub header_only: Option<u64>,
    /// 上の行から順の、詰めた画素。
    pub rows: Vec<Vec<u8>>,
    /// GIF のコマとプロパティ。
    pub animation: Option<crate::frames::Animation>,
    /// 大きさを指定せずに描くときの解像度。
    pub resolution: Resolution,
    /// 読んだファイルの形式。
    pub raw: RawFormat,
}

/// 流れの初めのバイトが PNG の署名か (読めないときの流れの位置が終わりになる)。
#[must_use]
pub fn png_signature(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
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
    palette: Palette,
    rows: Vec<Vec<u8>>,
}

impl Kept {
    fn direct(shape: Shape, rows: Vec<Vec<u8>>) -> Kept {
        Kept { shape, palette: Palette::default(), rows }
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
    Ok(Kept { shape, palette: Palette { flags: 0, colors: colors.to_vec() }, rows: rows(picture, copy)? })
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
    // ICO は目録の最後の絵だけを読む。他の絵も読めるものだけを受け取る。
    let chosen = match icon::entries(data) {
        Some(icons) => {
            let icons = icons?;
            for one in &icons {
                let Some(Ok(read)) = File::decoded_alone(one) else { return Err(Refusal::Unmeasured) };
                read.pictures.first().filter(|picture| picture.pixels.is_ok()).ok_or(Refusal::Unmeasured)?;
            }
            icons.into_iter().next_back()
        }
        None => None,
    };
    let data = match &chosen {
        Some(one) => one.as_slice(),
        None => data,
    };
    // `File::read` は ICO を読まない。
    let read = match &chosen {
        Some(one) => File::decoded_alone(one).ok_or(Refusal::Unmeasured)?,
        None => File::read(data),
    };
    let file = read.map_err(|unread| match unread {
        Unread::Fault(_) => Refusal::Invalid,
        Unread::Unmeasured => Refusal::Unmeasured,
    })?;
    let picture = file.pictures.first().ok_or(Refusal::Invalid)?;
    let container = file.container;
    if matches!(container, Container::Bmp | Container::Jpeg) && picture.pixels.is_err() {
        return Err(Refusal::Invalid);
    }
    let mut animation = None;
    let mut size = sake_geom::Size { width: picture.size.width, height: picture.size.height };
    let Kept { shape, palette, rows } = match container {
        Container::Png => png(picture, data)?,
        Container::Bmp => bmp(picture)?,
        Container::Jpeg => jpeg(picture)?,
        Container::Gif => {
            let (kept, frames, screen) = gif(&file, data)?;
            animation = Some(frames);
            size = screen;
            kept
        }
        Container::Ico if chosen.is_some() => Kept::direct(Shape::Argb32, rows(picture, copy)?),
        // CUR と、GDI+ の TIFF の読み方は測っていない。
        Container::Ico | Container::Tiff => return Err(Refusal::Unmeasured),
    };
    let raw = match container {
        Container::Png => RawFormat::Png,
        Container::Bmp => RawFormat::Bmp,
        Container::Jpeg => RawFormat::Jpeg,
        Container::Gif => RawFormat::Gif,
        Container::Ico => RawFormat::Icon,
        Container::Tiff => return Err(Refusal::Unmeasured),
    };
    let alpha = match shape {
        Shape::Argb32 if container == Container::Gif => palette_has_alpha(picture),
        Shape::Argb32 => true,
        Shape::Index1 | Shape::Index4 | Shape::Index8 | Shape::Rgb24 | Shape::Rgb32 => palette.flags & PALETTE_ALPHA != 0,
    };
    let gray_space = match container {
        // 透明度の無い灰色の PNG のうち 32 ビットで持つ物と、灰色の JPEG。
        Container::Png => shape == Shape::Argb32 && data.get(25) == Some(&0) && chunk(data, *b"tRNS").is_none(),
        Container::Jpeg => picture.format == Format::Gray8,
        Container::Bmp | Container::Gif | Container::Ico | Container::Tiff => false,
    };
    let space = if gray_space { GRAY_SPACE } else { RGB_SPACE };
    let alpha_flag = if alpha { HAS_ALPHA } else { 0 };
    let Density { stated, resolution } = density(container, data)?;
    let dpi = if stated { REAL_DPI } else { 0 };
    let header_only = if container == Container::Bmp { file.rest } else { None };
    let holds = if container == Container::Png { 2 } else { 3 };
    Ok(Loaded { shape, size, palette, flags: BASE | space | alpha_flag | dpi, holds, header_only, rows, resolution, raw, animation })
}

/// 絵のパレットに透明な色があるか。
fn palette_has_alpha(picture: &Picture) -> bool {
    picture.palette.as_ref().is_some_and(|palette| palette.colors().iter().any(|color| color >> 24 != 0xff))
}

#[cfg(test)]
mod tests;

mod formats;
mod exif;
mod icon;
mod raw;

use formats::{chunk, density, Density, png, bmp, jpeg, gif};
pub use formats::Resolution;
pub use raw::RawFormat;
