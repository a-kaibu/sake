//! 絵のファイルの形式ごとの読み方。

use sake_geom::Size;
use sake_vector::real::Real;
use super::*;

/// PNG の塊 `name` の中身 (画素の塊より前だけを探す)。
pub(super) fn chunk(data: &[u8], name: [u8; 4]) -> Option<&[u8]> {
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
pub(super) fn segments(data: &[u8], marker: u8) -> impl Iterator<Item = &[u8]> {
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
pub(super) fn exif_resolution(body: &[u8]) -> bool {
    let Some(tiff) = body.strip_prefix(b"Exif\0\0") else { return false };
    let big = tiff.starts_with(b"MM");
    let word = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) });
    let long = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) });
    let Some(start) = long(4).and_then(|at| usize::try_from(at).ok()) else { return false };
    (0..word(start).map(usize::from).absent(Absent::PastEnd, 0)).any(|entry| word(start.saturating_add(2).saturating_add(entry.saturating_mul(12))) == Some(0x011a))
}

/// ファイルの解像度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Density {
    /// ファイルが解像度を持つか (`GdipGetImageFlags` の旗)。
    pub(super) stated: bool,
    /// 大きさを指定せずに描くときの解像度。
    pub(super) resolution: Resolution,
}

/// 大きさを指定せずに描くときの、絵の解像度。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sake_save::Save)]
pub enum Resolution {
    /// 画素の数のままの大きさになる。
    #[default]
    Screen,
    /// 画面と違う、1 m の画素の数 (横と縦)。
    Meters([u32; 2]),
    /// 描く大きさを測っていない書き方 (JPEG の密度)。
    Unmeasured,
}

impl Resolution {
    /// 大きさを指定せずに描くときの幅と高さ。`pixels` は絵の画素の数。測っていなければ `None`。
    ///
    /// # 契約
    /// - 後: 画面と同じなら画素の数、1 m の画素の数なら 画素の数 × 96 / (数 × 0.0254) を単精度で求めた値 @proptest(sake_gdiplus_rules::loaded::tests::a_drawn_size_scales_with_the_resolution)
    #[must_use]
    pub fn drawn_size(self, pixels: Size<u32>) -> Option<[Real; 2]> {
        let [width, height] = [pixels.width, pixels.height].map(|side| Real::from_int(side.cast_signed()));
        match self {
            Resolution::Screen => Some([width, height]),
            Resolution::Meters([across, down]) => {
                let dots = |meter: u32| Real::from_int(meter.cast_signed()) * Real::of(254.0) / Real::of(10000.0);
                Some([width * Real::of(96.0) / dots(across), height * Real::of(96.0) / dots(down)])
            }
            Resolution::Unmeasured => None,
        }
    }
}

/// 大きさを省いて描く形を測った、1 m の画素の数の範囲 (guest/gdipdpr.golden)。
const MEASURED_METER: std::ops::RangeInclusive<u32> = 900..=30000;

/// 画面の 96 DPI と同じに扱われる、1 m の画素の数。実機で確かめた範囲だけ (guest/gdipdpi.golden)。
pub(super) const SCREEN_METER: std::ops::RangeInclusive<u32> = 3778..=3781;

/// 1 m の画素の数で書く解像度 (横, 縦の 4 バイトずつ) の 2 つの値。
fn meters(words: &[u8], read: fn([u8; 4]) -> u32) -> Option<[u32; 2]> {
    let (&across, rest) = words.split_first_chunk()?;
    Some([read(across), read(*rest.first_chunk()?)])
}

/// ファイルの解像度。
pub(super) fn density(container: Container, data: &[u8]) -> Result<Density, Refusal> {
    let unstated = Density { stated: false, resolution: Resolution::Screen };
    let by_meter = |[across, down]: [u32; 2]| {
        let screen = SCREEN_METER.contains(&across) && SCREEN_METER.contains(&down);
        // 大きさは 1 m の画素の数が測った範囲の中の時だけ分かっている。
        let measured = |meter: u32| MEASURED_METER.contains(&meter);
        let resolution = match (screen, measured(across) && measured(down)) {
            (true, _) => Resolution::Screen,
            (false, true) => Resolution::Meters([across, down]),
            (false, false) => Resolution::Unmeasured,
        };
        Density { stated: across != 0 && down != 0, resolution }
    };
    Ok(match container {
        Container::Gif => Density { stated: true, resolution: Resolution::Screen },
        Container::Bmp => {
            let header = u32::from_le_bytes(*data.get(14..).and_then(|rest| rest.first_chunk()).ok_or(Refusal::Invalid)?);
            match data.get(38..).filter(|_| header >= 40).and_then(|words| meters(words, u32::from_le_bytes)) {
                Some([0, 0]) | None => unstated,
                Some(words) => by_meter(words),
            }
        }
        Container::Png => match chunk(data, *b"pHYs") {
            Some(body) if body.get(8) == Some(&1) => match meters(body, u32::from_be_bytes) {
                Some(words) => by_meter(words),
                None => unstated,
            },
            _ => unstated,
        },
        Container::Jpeg => {
            if segments(data, 0xe1).any(exif_resolution) {
                return Err(Refusal::Unmeasured);
            }
            match segments(data, 0xe0).find(|body| body.starts_with(b"JFIF\0") && body.get(7).is_some_and(|&unit| unit != 0)) {
                Some(body) => Density { stated: true, resolution: if body.get(7..12) == Some(&[1, 0, 96, 0, 96]) { Resolution::Screen } else { Resolution::Unmeasured } },
                None => unstated,
            }
        }
    })
}

/// PNG の絵を持ち直す。
pub(super) fn png(picture: &Picture, data: &[u8]) -> Result<Kept, Refusal> {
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
pub(super) fn bmp(picture: &Picture) -> Result<Kept, Refusal> {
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
pub(super) fn jpeg(picture: &Picture) -> Result<Kept, Refusal> {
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
pub(super) fn gif(file: &File, data: &[u8]) -> Result<Kept, Refusal> {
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
