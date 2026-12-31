//! JPEG の Exif の縮小の絵。
//!
//! 全て Windows 実機 (guest/wicthumb.golden) で測った。縮小の絵は、初めの `Exif` の APP1 の、二つ目の IFD の指す JPEG。

use super::{Picture, Shrink, read};
use crate::Size;
use crate::scale::signed;

/// 縮小の絵を探した答え。
#[derive(Debug)]
pub enum Thumb {
    /// 縮小の絵が無いか、JPEG の見出しまで読めない。
    Missing,
    /// 縮小の絵の見出しは読めたが、使えない (画素の数が主の絵より多いか、画素が読めない)。
    Refused,
    /// 縮小の絵。解像度は Exif の値を優先する。
    Made(Box<Picture>),
}

/// TIFF の塊と、数の並び。
#[derive(Clone, Copy)]
struct Tiff<'data> {
    data: &'data [u8],
    little: bool,
}

impl Tiff<'_> {
    fn short(self, at: usize) -> Option<u16> {
        let bytes = *self.data.get(at..)?.first_chunk()?;
        Some(if self.little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    fn long(self, at: usize) -> Option<u32> {
        let bytes = *self.data.get(at..)?.first_chunk()?;
        Some(if self.little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) })
    }

    fn size(self, at: usize) -> Option<usize> {
        usize::try_from(self.long(at)?).ok()
    }

    /// 位置 `ifd` の IFD の、番号 `tag` で型が `kind` の初めの項目の位置。
    fn entry(self, ifd: usize, tag: u16, kind: u16) -> Option<usize> {
        let count = usize::from(self.short(ifd)?);
        for index in 0..count {
            let entry = ifd.saturating_add(2).saturating_add(index.saturating_mul(12));
            if self.short(entry)? == tag {
                return (self.short(entry.saturating_add(2))? == kind).then_some(entry);
            }
        }
        None
    }

    /// 項目の分数の値。分子か分母が 0 なら `None`。分子が 1 の分数は分母の値になる。
    fn fraction(self, ifd: usize, tag: u16) -> Option<f32> {
        let at = self.size(self.entry(ifd, tag, RATIONAL)?.saturating_add(8))?;
        let (top, bottom) = (self.long(at)?.cast_signed(), self.long(at.saturating_add(4))?.cast_signed());
        if top == 0 || bottom == 0 {
            return None;
        }
        if top == 1 {
            return Some(signed(i64::from(bottom)));
        }
        Some(signed(i64::from(top)) / signed(i64::from(bottom)))
    }
}

const LONG: u16 = 4;
const SHORT: u16 = 3;
const RATIONAL: u16 = 5;
const COMPRESSION: u16 = 0x0103;
const ACROSS: u16 = 0x011a;
const DOWN: u16 = 0x011b;
const UNIT: u16 = 0x0128;
const DATA_AT: u16 = 0x0201;
const DATA_LEN: u16 = 0x0202;

/// 初めの `Exif` の APP1 の TIFF の塊の、ファイルの中の始まりと長さ。
fn exif(data: &[u8]) -> Option<(usize, usize)> {
    let mut at = 2_usize;
    loop {
        let &[sign, marker, high, low] = data.get(at..)?.first_chunk::<4>()?;
        if sign != 0xff || marker == 0xda {
            return None;
        }
        if marker == 0xff {
            // 印の前の埋め草。
            at = at.saturating_add(1);
            continue;
        }
        let length = usize::from(u16::from_be_bytes([high, low])).max(2);
        let body = data.get(at.saturating_add(4)..at.saturating_add(2).saturating_add(length))?;
        if marker == 0xe1 && body.starts_with(b"Exif\0\0") {
            return Some((at.saturating_add(10), body.len().saturating_sub(6)));
        }
        at = at.saturating_add(2).saturating_add(length);
    }
}

/// 二つ目の IFD の指す縮小の絵の中身と、Exif の解像度。
fn found(data: &[u8]) -> Option<(&[u8], Option<[f64; 2]>)> {
    let (start, length) = exif(data)?;
    let block = data.get(start..start.saturating_add(length))?;
    let little = match block.first_chunk::<2>()? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let tiff = Tiff { data: block, little };
    let first = tiff.size(4)?;
    let count = usize::from(tiff.short(first)?);
    let ifd = tiff.size(first.saturating_add(2).saturating_add(count.saturating_mul(12)))?;
    if ifd == 0 {
        return None;
    }
    if let Some(entry) = tiff.entry(ifd, COMPRESSION, SHORT)
        && tiff.short(entry.saturating_add(8))? != 6
    {
        return None;
    }
    let at = tiff.size(tiff.entry(ifd, DATA_AT, LONG)?.saturating_add(8))?;
    let len = tiff.size(tiff.entry(ifd, DATA_LEN, LONG)?.saturating_add(8))?;
    if at >= length || len > length {
        return None;
    }
    // 中身は APP1 の塊の後ろまで続いてよい。
    let from = start.saturating_add(at);
    let bytes = data.get(from..from.saturating_add(len).min(data.len()))?;
    bytes.starts_with(super::SIGNATURE).then(|| (bytes, resolution(tiff, ifd)))
}

/// Exif の解像度。単位がインチかセンチで、横と縦の両方があるときだけ。
fn resolution(tiff: Tiff<'_>, ifd: usize) -> Option<[f64; 2]> {
    let unit = tiff.short(tiff.entry(ifd, UNIT, SHORT)?.saturating_add(8))?;
    let scale: f32 = match unit {
        2 => 1.0,
        3 => 2.54,
        _ => return None,
    };
    let (across, down) = (tiff.fraction(ifd, ACROSS)?, tiff.fraction(ifd, DOWN)?);
    Some([across, down].map(|value| f64::from(value * scale)))
}

/// 画素の数。
fn area(size: Size) -> u64 {
    u64::from(size.width).saturating_mul(u64::from(size.height))
}

/// JPEG `data` の、大きさ `main` の絵の縮小の絵。
///
/// # 契約
/// - 後: 中身が JPEG の見出しまで読めなければ `Missing`、画素の数が主の絵より多いか画素が読めなければ `Refused`。解像度は Exif の値、無ければ縮小の絵の JFIF の値 @test(sake::guests wicthumb::the_default_host_matches_windows) @test(a_thumbnail_never_has_more_pixels_than_the_main_picture) @test(broken_files_answer)
#[must_use]
pub fn thumbnail(data: &[u8], main: Size) -> Thumb {
    let Some((bytes, resolution)) = found(data) else { return Thumb::Missing };
    let Ok(mut picture) = read(bytes, Shrink::Whole) else { return Thumb::Missing };
    // 比べるのは辺の長さではなく画素の数。
    if area(picture.size) > area(main) || picture.pixels.is_err() {
        return Thumb::Refused;
    }
    if let Some(resolution) = resolution {
        picture.resolution = resolution;
    }
    Thumb::Made(Box::new(picture))
}

#[cfg(test)]
mod tests;
