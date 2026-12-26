//! PNG の画素。深さ 1・2・4・8 と 16 の灰色・三色・灰色と透明度・四色と、パレットを読む (guest/d3dxtexpng.golden、
//! d3dxtexwide.golden、d3dxtexpal.golden、d3dxtexbmp.golden で測った物)。
//!
//! 画素の流れは [`sake_image`] が解く。d3dx は灰色を L8、透明度のある灰色を A8L8 の画素にする。パレットの画像は
//! 索引とパレットのまま持つ。

use sake_image::{File, Format as Pixel, Palette, Picture, Stream, png_stream};
use sake_num::{Absent, OrAbsent as _};
use sake_raster::single::floor_i32;

use super::{Bitmap, Indexed, Unread, packed};
use crate::load::Format;

/// 絵の一行の詰め直し方。
#[derive(Clone, Copy)]
enum Convert {
    /// そのまま (灰色を L8、四色と透明色のある三色を A8R8G8B8 に)。
    Same,
    /// 透明色のある灰色。番目が灰色の値で、透明度はパレットの色が持つ。
    KeyedGray,
    /// 灰色と透明度を A8L8 に。
    GrayAlpha,
    /// 三色を X8R8G8B8 に。
    Opaque,
}

impl Convert {
    /// `row` を詰め直して `out` に足す。パレットが足りなければ `None`。
    fn row(self, row: &[u8], palette: Option<&Palette>, out: &mut Vec<u8>) -> Option<()> {
        match self {
            Convert::Same => out.extend_from_slice(row),
            Convert::KeyedGray => {
                let colors = palette?.colors();
                for &gray in row {
                    let [.., alpha] = colors.get(usize::from(gray))?.to_le_bytes();
                    out.extend_from_slice(&[gray, alpha]);
                }
            }
            Convert::GrayAlpha => {
                for &[gray, _, _, alpha] in row.as_chunks::<4>().0 {
                    out.extend_from_slice(&[gray, alpha]);
                }
            }
            Convert::Opaque => {
                for &[blue, green, red] in row.as_chunks::<3>().0 {
                    out.extend_from_slice(&[blue, green, red, 0xFF]);
                }
            }
        }
        Some(())
    }
}

/// PNG の見出しの、深さと色の種類の位置。
const DEPTH: usize = 24;
const COLOR: usize = 25;

/// 色の種類の、パレット。
const PALETTE: u8 = 3;
/// libpng が画素に掛ける補正を省く、1 からのずれ。
const UNCHANGED: f64 = 0.05;
/// 画面の γ。
const SCREEN: f64 = 2.2;

/// 画素を補正するときの、gAMA の塊の値。sRGB があるか、補正が要らなければ `None`。
fn gamma(data: &[u8]) -> Option<f64> {
    let mut rest = data.get(8..)?;
    let mut gamma = None;
    while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
        let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).ok()?;
        match &[n0, n1, n2, n3] {
            b"sRGB" => return None,
            b"gAMA" => gamma = after.first_chunk::<4>().map(|bytes| f64::from(u32::from_be_bytes(*bytes)) / 100_000.0),
            b"IDAT" => break,
            _ => {}
        }
        rest = after.get(length.checked_add(4)?..)?;
    }
    let file = gamma?;
    if (file * SCREEN - 1.0).abs() < UNCHANGED {
        return None;
    }
    Some(file)
}

/// gAMA と sRGB の塊が決める、色の値の写し方。sRGB があるか、補正が要らなければ `None`。
///
/// # 契約
/// - 後: `255 * (v / 255) ^ (1 / (γ * 2.2))` の四捨五入の表 @test(sake::guests d3dxtexpng::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも
fn correction(data: &[u8]) -> Option<[u8; 256]> {
    let power = 1.0 / (gamma(data)? * SCREEN);
    let mut table = [0; 256];
    for (value, to) in (0_u8..=255).zip(table.iter_mut()) {
        let made = floor_i32(libm::pow(f64::from(value) / 255.0, power) * 255.0 + 0.5);
        *to = u8::try_from(made.clamp(0, 255)).ok()?;
    }
    Some(table)
}

/// `data` の画素。
///
/// # 契約
/// - 拒む: 画素の流れが壊れていれば `Broken`。深さと色の種類の組が PNG に無いか、知らないフィルタの PNG は `Unmeasured` @test(sake::guests d3dxtexpng::the_default_host_matches_windows)
/// - 後: 深さ 8 の灰色は L8、透明度か透明色のある灰色は A8L8、三色は X8R8G8B8、透明色のある三色と四色は A8R8G8B8。深さ 16 は透明度の無い灰色が L16、他は A16B16G16R16 @test(sake::guests d3dxtexpng::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn decode(data: &[u8]) -> Result<Bitmap, Unread> {
    match png_stream(data) {
        Ok(Stream::Whole) => read(data).ok_or(Unread::Unmeasured),
        Ok(Stream::Broken) => Err(Unread::Broken),
        Ok(Stream::Odd) | Err(_) => Err(Unread::Unmeasured),
    }
}

/// 流れの揃った PNG の画素。扱う形でなければ `None`。
fn read(data: &[u8]) -> Option<Bitmap> {
    let (depth, color) = (*data.get(DEPTH)?, *data.get(COLOR)?);
    if color == PALETTE {
        return paletted(data, depth);
    }
    if depth == 16 {
        return wide(data, color);
    }
    if color == 0 && matches!(depth, 1 | 2 | 4) {
        return shallow(data, depth);
    }
    if depth != 8 {
        return None;
    }
    let file = File::read(data).ok()?;
    let picture = file.pictures.first()?;
    let (format, convert) = match (color, picture.format) {
        (0, Pixel::Gray8) => (Format::L8, Convert::Same),
        (0, Pixel::Index(_)) => (Format::A8L8, Convert::KeyedGray),
        (2, Pixel::Bgr24) => (Format::X8R8G8B8, Convert::Opaque),
        (2 | 6, Pixel::Bgra32) => (Format::A8R8G8B8, Convert::Same),
        (4, Pixel::Bgra32) => (Format::A8L8, Convert::GrayAlpha),
        _ => return None,
    };
    let mut bitmap = converted(picture, format, convert)?;
    if let Some(table) = correction(data) {
        correct(&mut bitmap, &table);
    }
    Some(bitmap)
}

/// 深さ 1・2・4・8 の索引の画像の、左上からの索引。
fn indices(picture: &Picture, depth: u8) -> Option<Vec<u8>> {
    let rows = picture.pixels.as_ref().ok()?;
    let width = usize::try_from(picture.size.width).ok()?;
    let mut indices = Vec::new();
    for y in 0..picture.size.height {
        indices.extend(packed::unpack(rows.row(y), depth, width)?);
    }
    Some(indices)
}

/// パレットの PNG の画素。色の補正はパレットに掛ける。
fn paletted(data: &[u8], depth: u8) -> Option<Bitmap> {
    let file = File::read(data).ok()?;
    let picture = file.pictures.first()?;
    let indices = indices(picture, depth)?;
    let mut colors = picture.palette.as_ref()?.colors().to_vec();
    if let Some(table) = correction(data) {
        for color in &mut colors {
            let [blue, green, red, alpha] = color.to_le_bytes();
            // パレットの色には同じ表が二度掛かる (guest/d3dxtexpal.golden の "pal gamma")。
            let [blue, green, red] = [blue, green, red].map(|value| looked_up(&table, looked_up(&table, value)));
            *color = u32::from_le_bytes([blue, green, red, alpha]);
        }
    }
    let indexed = Indexed::new(&colors, indices);
    Some(Bitmap { format: Format::A8R8G8B8, bytes: indexed.expanded(), indexed: Some(indexed), blocks: None })
}

/// 深さ 1・2・4 の灰色の PNG の画素。透明色があれば A8L8、無ければ L8。
fn shallow(data: &[u8], depth: u8) -> Option<Bitmap> {
    let file = File::read(data).ok()?;
    let picture = file.pictures.first()?;
    // 段の値を 0 から 255 に広げる掛け数。
    let step: u8 = match depth {
        1 => 255,
        2 => 85,
        _ => 17,
    };
    let levels = indices(picture, depth)?;
    // 透明色のある PNG にはパレットがあり、透明な段は色も 0 になるので、灰色は段の値から作る。
    let (format, bytes) = match &picture.palette {
        Some(palette) => {
            let colors = palette.colors();
            let mut bytes = Vec::new();
            for level in levels {
                let [.., alpha] = colors.get(usize::from(level))?.to_le_bytes();
                bytes.extend_from_slice(&[level.saturating_mul(step), alpha]);
            }
            (Format::A8L8, bytes)
        }
        None => (Format::L8, levels.into_iter().map(|level| level.saturating_mul(step)).collect()),
    };
    let mut bitmap = Bitmap { format, bytes, indexed: None, blocks: None };
    if let Some(table) = correction(data) {
        correct(&mut bitmap, &table);
    }
    Some(bitmap)
}

/// `table` の `value` 番目。
fn looked_up(table: &[u8; 256], value: u8) -> u8 {
    table.get(usize::from(value)).copied().absent(Absent::PastEnd, value)
}

/// 深さ 16 の PNG の画素。透明度のある灰色と色は A16B16G16R16、透明度の無い灰色は L16。
fn wide(data: &[u8], color: u8) -> Option<Bitmap> {
    let file = File::read(data).ok()?;
    let picture = file.pictures.first()?;
    let (format, channels, step) = match (color, picture.format) {
        (0, Pixel::Gray16) => (Format::L16, 1, 2),
        (2, Pixel::Rgb48) => (Format::A16B16G16R16, 3, 6),
        (0 | 2 | 4 | 6, Pixel::Rgba64) => (Format::A16B16G16R16, 4, 8),
        _ => return None,
    };
    let rows = picture.pixels.as_ref().ok()?;
    let width = usize::try_from(picture.size.width).ok()?;
    let power = gamma(data).map(|file| 1.0 / (file * SCREEN));
    let mut bytes = Vec::new();
    for y in 0..picture.size.height {
        for pixel in rows.row(y).chunks_exact(step).take(width) {
            for (channel, value) in pixel.as_chunks::<2>().0.iter().enumerate() {
                let value = u16::from_le_bytes(*value);
                let value = match power {
                    Some(power) if channel < 3 => corrected(value, power)?,
                    Some(_) | None => value,
                };
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            if channels == 3 {
                bytes.extend_from_slice(&u16::MAX.to_le_bytes());
            }
        }
    }
    Some(Bitmap { format, bytes, indexed: None, blocks: None })
}

/// `65535 * (value / 65535) ^ power` の四捨五入。
fn corrected(value: u16, power: f64) -> Option<u16> {
    let top = f64::from(u16::MAX);
    let made = floor_i32(libm::pow(f64::from(value) / top, power) * top + 0.5);
    u16::try_from(made.clamp(0, i32::from(u16::MAX))).ok()
}

/// 色の成分を `table` で写す。透明度は変えない。
fn correct(bitmap: &mut Bitmap, table: &[u8; 256]) {
    let (step, colors) = match bitmap.format {
        Format::L8 => (1, 1),
        Format::A8L8 => (2, 1),
        Format::R8G8B8 | Format::A8R8G8B8 | Format::X8R8G8B8 | Format::R5G6B5 | Format::X1R5G5B5 | Format::A1R5G5B5 | Format::A4R4G4B4 | Format::A8 | Format::X4R4G4B4 | Format::A8B8G8R8 | Format::X8B8G8R8 => (4, 3),
        // 16 bit の画素は [`wide`] が補正する。
        Format::L16 | Format::A16B16G16R16 | Format::A2B10G10R10 | Format::A2R10G10B10 => return,
    };
    for pixel in bitmap.bytes.chunks_exact_mut(step) {
        for value in pixel.iter_mut().take(colors) {
            *value = looked_up(table, *value);
        }
    }
}

/// 絵の行を `convert` で詰め直す。
fn converted(picture: &Picture, format: Format, convert: Convert) -> Option<Bitmap> {
    let rows = picture.pixels.as_ref().ok()?;
    let mut bytes = Vec::new();
    for y in 0..picture.size.height {
        convert.row(rows.row(y), picture.palette.as_ref(), &mut bytes)?;
    }
    Some(Bitmap { format, bytes, indexed: None, blocks: None })
}
