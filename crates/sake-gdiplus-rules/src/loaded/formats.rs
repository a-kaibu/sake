//! 絵のファイルの形式ごとの読み方。

use sake_geom::Size;
use sake_vector::real::Real;
use super::*;
use super::exif;
use crate::frames::{self, Animation, Canvas, Header, Layer};
use sake_image::{Stage, gif_stage};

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

/// JPEG の区画の印と中身 (画素の始まりより前だけ)。
pub(super) fn segments(data: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = data.get(2..).absent_default(Absent::PastEnd);
    std::iter::from_fn(move || {
        let [0xff, kind, high, low] = *rest.first_chunk::<4>()? else { return None };
        if kind == 0xda {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([high, low]));
        let body = rest.get(4..2_usize.checked_add(length)?)?;
        rest = rest.get(2_usize.checked_add(length)?..)?;
        Some((kind, body))
    })
}

/// ファイルの解像度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Density {
    /// ファイルが解像度を持つか (`GdipGetImageFlags` の旗)。
    pub(super) stated: bool,
    /// 大きさを指定せずに描くときの解像度。
    pub(super) resolution: Resolution,
}

/// 絵の解像度 (1 インチの画素の数。横と縦の単精度のビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Resolution([u32; 2]);

impl Default for Resolution {
    fn default() -> Resolution {
        Resolution::SCREEN
    }
}

impl Resolution {
    /// 画面の 96 DPI。
    pub const SCREEN: Resolution = Resolution([Real::of(96.0).bits(); 2]);

    /// 1 インチの画素の数 `dots` (横と縦)。
    #[must_use]
    pub const fn of_dots([across, down]: [Real; 2]) -> Resolution {
        Resolution([across.bits(), down.bits()])
    }

    /// 横と縦を入れ替えたもの。
    #[must_use]
    pub const fn swapped(self) -> Resolution {
        let Resolution([across, down]) = self;
        Resolution([down, across])
    }

    /// 1 m の画素の数 (横と縦) の書き方。
    ///
    /// # 契約
    /// - 後: 数 × 254 / 10000 を単精度で順に求めた値 (guest/gdipres.golden) @proptest(sake_gdiplus_rules::loaded::tests::a_meter_count_is_a_resolution)
    #[must_use]
    pub fn of_meters(meters: [u32; 2]) -> Resolution {
        Resolution::of_dots(meters.map(|meter| Real::from_int(meter.cast_signed()) * Real::of(254.0) / Real::of(10000.0)))
    }

    /// 横と縦の 1 インチの画素の数。
    #[must_use]
    pub const fn dots(self) -> [Real; 2] {
        let [across, down] = self.0;
        [Real::from_bits(across), Real::from_bits(down)]
    }

    /// 画面と同じに扱う解像度か。
    ///
    /// # 契約
    /// - 後: 横も縦も [`SCREEN_METER`] の解像度の範囲 (96 を含む) なら真 (guest/gdipdpi.golden) @proptest(sake_gdiplus_rules::loaded::tests::a_meter_count_is_a_resolution)
    #[must_use]
    pub fn is_screen(self) -> bool {
        let [lowest, highest] = [*SCREEN_METER.start(), *SCREEN_METER.end()].map(|meter| Resolution::of_meters([meter; 2]).dots()[0]);
        self.dots().into_iter().all(|dots| lowest.at_most(dots) && dots.at_most(highest))
    }

    /// 大きさを指定せずに描くときの幅と高さ。`pixels` は絵の画素の数。測っていなければ `None`。
    ///
    /// # 契約
    /// - 後: 画面と同じなら画素の数、他は 画素の数 × 96 / dpi を単精度で求めた値。dpi が測った範囲の外なら `None` @proptest(sake_gdiplus_rules::loaded::tests::a_drawn_size_scales_with_the_resolution)
    #[must_use]
    pub fn drawn_size(self, pixels: Size<u32>) -> Option<[Real; 2]> {
        let [width, height] = [pixels.width, pixels.height].map(|side| Real::from_int(side.cast_signed()));
        if self.is_screen() {
            return Some([width, height]);
        }
        let [across, down] = self.dots();
        if ![across, down].into_iter().all(|dots| Real::ONE.at_most(dots) && dots.at_most(MOST_DOTS)) {
            return None;
        }
        Some([width * Real::of(96.0) / across, height * Real::of(96.0) / down])
    }
}

/// 絵の元の形式 (`GdipGetImageRawFormat`)。読んだファイルの形式か、メモリの絵。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sake_save::Save)]
pub enum RawFormat {
    /// 読んだのでない絵と、回した絵。
    #[default]
    Memory,
    /// BMP のファイル。
    Bmp,
    /// JPEG のファイル。
    Jpeg,
    /// PNG のファイル。
    Png,
    /// GIF のファイル。
    Gif,
    /// ICO のファイル。
    Icon,
}

impl RawFormat {
    /// 形式を表す GUID の並び。
    ///
    /// # 契約
    /// - 後: `{b96b3caX-0728-11d3-9d7b-0000f81ef32e}` の 16 バイト。X は形式ごとに違う @proptest(sake_gdiplus_rules::loaded::tests::each_raw_format_has_its_own_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        let low = match self {
            RawFormat::Memory => 0xaa,
            RawFormat::Bmp => 0xab,
            RawFormat::Jpeg => 0xae,
            RawFormat::Png => 0xaf,
            RawFormat::Gif => 0xb0,
            RawFormat::Icon => 0xb5,
        };
        [low, 0x3c, 0x6b, 0xb9, 0x28, 0x07, 0xd3, 0x11, 0x9d, 0x7b, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e]
    }
}

/// 大きさを省いて描く形を測った dpi の上限 (guest/gdipexif.golden)。
const MOST_DOTS: Real = Real::of(65535.0);

/// 画面の 96 DPI と同じに扱われる、1 m の画素の数。実機で確かめた範囲だけ (guest/gdipdpi.golden)。
pub(super) const SCREEN_METER: std::ops::RangeInclusive<u32> = 3778..=3781;

/// 1 m の画素の数で書く解像度 (横, 縦の 4 バイトずつ) の 2 つの値。
fn meters(words: &[u8], read: fn([u8; 4]) -> u32) -> Option<[u32; 2]> {
    let (&across, rest) = words.split_first_chunk()?;
    Some([read(across), read(*rest.first_chunk()?)])
}

/// ファイルの解像度。
pub(super) fn density(container: Container, data: &[u8]) -> Result<Density, Refusal> {
    let unstated = Density { stated: false, resolution: Resolution::SCREEN };
    let by_meter = |[across, down]: [u32; 2]| {
        // 0 か符号付きで負の数は、解像度が無いのと同じ (guest/gdipres.golden)。
        if [across, down].into_iter().any(|meter| meter.cast_signed() <= 0) {
            return unstated;
        }
        Density { stated: true, resolution: Resolution::of_meters([across, down]) }
    };
    Ok(match container {
        Container::Gif => Density { stated: true, resolution: Resolution::SCREEN },
        Container::Bmp => {
            let header = u32::from_le_bytes(*data.get(14..).and_then(|rest| rest.first_chunk()).ok_or(Refusal::Invalid)?);
            match data.get(38..).filter(|_| header >= 40).and_then(|words| meters(words, u32::from_le_bytes)) {
                Some(words) => by_meter(words),
                None => unstated,
            }
        }
        Container::Png => match chunk(data, *b"pHYs") {
            Some(body) if body.get(8) == Some(&1) => match meters(body, u32::from_be_bytes) {
                Some(words) => by_meter(words),
                None => unstated,
            },
            _ => unstated,
        },
        Container::Jpeg => exif::density(data)?,
        Container::Ico => unstated,
        Container::Tiff => return Err(Refusal::Unmeasured),
    })
}

/// PNG の絵を持ち直す。
pub(super) fn png(picture: &Picture, data: &[u8]) -> Result<Kept, Refusal> {
    let color = *data.get(25).ok_or(Refusal::Invalid)?;
    let transparent = chunk(data, *b"tRNS").is_some();
    let width = picture.size.width;
    let gray = color == 0 && !transparent;
    match picture.format {
        Format::BlackWhite => Ok(Kept { shape: Shape::Index1, palette: Palette { flags: 0, colors: vec![0xff00_0000, 0xffff_ffff] }, rows: rows(picture, copy)? }),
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
            Ok(Kept { shape: Shape::Index8, palette: Palette { flags: PALETTE_GRAY, colors }, rows: rows(picture, copy)? })
        }
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 | Format::Index(_) => Err(Refusal::Unmeasured),
    }
}

/// GIF の絵を持ち直す。絵が一つなら 8 ビットの索引で、複数なら画面に順に重ねた 32 ビット。コマとプロパティも作る。
pub(super) fn gif(file: &File, data: &[u8]) -> Result<(Kept, Animation, Size<u32>), Refusal> {
    let picture = file.pictures.first().ok_or(Refusal::Invalid)?;
    let stage = gif_stage(data).ok_or(Refusal::Unmeasured)?;
    let Format::Index(depth) = picture.format else { return Err(Refusal::Unmeasured) };
    if stage.shown.len() != file.pictures.len() {
        return Err(Refusal::Unmeasured);
    }
    let screen = Size { width: stage.screen.0, height: stage.screen.1 };
    let global = stage.global.as_deref().map(|colors| (colors, stage.background));
    let items = frames::items(Header { shown: &stage.shown, loops: stage.loops, global });
    let count = u32::try_from(file.pictures.len()).map_err(|_| Refusal::Unmeasured)?;
    if file.pictures.len() > 1 {
        let mut frames = composed(file, &stage)?;
        let first = frames.first().ok_or(Refusal::Invalid)?;
        let width = sake_num::host_len(stage.screen.0.checked_mul(4).ok_or(Refusal::Unmeasured)?);
        let rows = first.chunks(width.max(1)).map(<[u8]>::to_vec).collect();
        frames.shrink_to_fit();
        return Ok((Kept::direct(Shape::Argb32, rows), Animation { count, frames, items }, screen));
    }
    if (picture.size.width, picture.size.height) != stage.screen {
        return Err(Refusal::Unmeasured);
    }
    let colors = picture.palette.as_ref().ok_or(Refusal::Unmeasured)?.colors();
    let flags = if colors.iter().any(|color| color >> 24 != 0xff) { PALETTE_ALPHA } else { 0 };
    let width = picture.size.width;
    let rows = rows(picture, |row| indices(row, depth, width).collect())?;
    Ok((Kept { shape: Shape::Index8, palette: Palette { flags, colors: colors.to_vec() }, rows }, Animation { count, frames: Vec::new(), items }, screen))
}

/// 絵を順に画面に重ねたコマ。下地は、初めの絵に透明な番目があればその色の透明、無ければ全体の表の背景の色。
fn composed(file: &File, stage: &Stage) -> Result<Vec<Vec<u8>>, Refusal> {
    let first = file.pictures.first().ok_or(Refusal::Invalid)?;
    let transparent = stage.shown.first().and_then(|shown| shown.clear);
    let ground = match transparent {
        Some(index) => first.palette.as_ref().and_then(|palette| palette.colors().get(usize::from(index)).copied()),
        None => stage.global.as_ref().and_then(|colors| colors.get(usize::from(stage.background)).copied()),
    }
    .ok_or(Refusal::Unmeasured)?;
    let mut layers = Vec::with_capacity(file.pictures.len());
    for (picture, &shown) in file.pictures.iter().zip(&stage.shown) {
        let Format::Index(depth) = picture.format else { return Err(Refusal::Unmeasured) };
        let colors = picture.palette.as_ref().ok_or(Refusal::Unmeasured)?.colors().to_vec();
        let width = picture.size.width;
        let rows = rows(picture, |row| indices(row, depth, width).collect())?;
        layers.push(Layer { shown, width, rows, colors });
    }
    frames::compose(Canvas { size: Size { width: stage.screen.0, height: stage.screen.1 }, ground, layers: &layers }).ok_or(Refusal::Unmeasured)
}
