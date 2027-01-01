//! ページの画素。

use sake_num::{Absent, OrAbsent as _};

use super::ifd::{Order, Page};
use super::packed::Compression;
use crate::file::{Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Palette, Size};

/// 読む絵の一辺の上限。
const LARGEST: u32 = 0x1_0000;

/// 帯の画素を絵の画素にする直し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turned {
    /// そのまま。
    Kept,
    /// 全てのビットを裏返す (0 が白の灰色)。
    Inverted,
    /// 3 バイトの画素の赤と青を入れ替える。
    Swapped,
    /// 4 バイトの画素の赤と青を入れ替える。
    SwappedAlpha,
}

impl Turned {
    /// 行 `row` を直す。
    ///
    /// # 契約
    /// - 後: 長さは同じ @test(tiff_pages_are_decoded)
    fn turn(self, row: &mut [u8]) {
        match self {
            Turned::Kept => {}
            Turned::Inverted => row.iter_mut().for_each(|byte| *byte = !*byte),
            Turned::Swapped => row.as_chunks_mut::<3>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2)),
            Turned::SwappedAlpha => row.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2)),
        }
    }
}

/// ページの画素の作り。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    /// 大きさ。
    size: Size,
    /// 一つの画素のビット数。
    bits: u32,
    /// 一つの画素の値の数。
    samples: u32,
    /// 絵の形式。
    format: Format,
    /// 直し方。
    turned: Turned,
    /// パレット。
    palette: Option<Palette>,
}

/// ページの画素の作りを読む。
///
/// # 契約
/// - 拒む: 測っていない大きさ・値の数と深さ・色の組み合わせは `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 形式と直し方 @test(tiff_pages_are_decoded)
fn layout(page: &Page) -> Result<Layout, Unread> {
    let size = Size { width: page.single(256, None)?, height: page.single(257, None)? };
    if !(1..=LARGEST).contains(&size.width) || !(1..=LARGEST).contains(&size.height) {
        return Err(Unread::Unmeasured);
    }
    let samples = page.single(277, Some(1))?;
    let depths = page.numbers(258)?.absent(Absent::Omitted, &[1]);
    let Some(&bits) = depths.first() else { return Err(Unread::Unmeasured) };
    if usize::try_from(samples).ok() != Some(depths.len()) || depths.iter().any(|&other| other != bits) {
        return Err(Unread::Unmeasured);
    }
    // 上から下でない値の並び、面を分けた画素、整数でない値は読み方が違う。
    if page.single(266, Some(1))? != 1 || page.single(284, Some(1))? != 1 || page.numbers(339)?.is_some_and(|formats| formats.iter().any(|&format| format != 1)) {
        return Err(Unread::Unmeasured);
    }
    let photometric = page.single(262, Some(0))?;
    let extra = page.numbers(338)?;
    let depth = match bits {
        1 => Some(Depth::One),
        4 => Some(Depth::Four),
        8 => Some(Depth::Eight),
        _ => None,
    };
    let (format, turned, palette) = match (photometric, samples, bits, extra) {
        (0, 1, 1, None) => (Format::BlackWhite, Turned::Inverted, None),
        (1, 1, 1, None) => (Format::BlackWhite, Turned::Kept, None),
        (1, 1, 4, None) => (Format::Gray4, Turned::Kept, None),
        (0, 1, 8, None) => (Format::Gray8, Turned::Inverted, None),
        (1, 1, 8, None) => (Format::Gray8, Turned::Kept, None),
        (1, 1, 16, None) => (Format::Gray16, Turned::Kept, None),
        (2, 3, 8, None) => (Format::Bgr24, Turned::Swapped, None),
        (2, 3, 16, None) => (Format::Rgb48, Turned::Kept, None),
        (2, 4, 8, Some(&[1])) => (Format::Pbgra32, Turned::SwappedAlpha, None),
        (2, 4, 8, None | Some(&[2])) => (Format::Bgra32, Turned::SwappedAlpha, None),
        (3, 1, _, None) => {
            let depth = depth.ok_or(Unread::Unmeasured)?;
            (Format::Index(depth), Turned::Kept, Some(palette(page, depth)?))
        }
        (5, 4, 8, None) => (Format::Cmyk32, Turned::Kept, None),
        _ => return Err(Unread::Unmeasured),
    };
    // 16 ビットの値の大きい桁からの並びは測っていない。
    if bits == 16 && page.order == Order::Big {
        return Err(Unread::Unmeasured);
    }
    Ok(Layout { size, bits, samples, format, turned, palette })
}

/// パレットの札の、赤・緑・青の順の並びの色。16 ビットの値を 257 で割る (切り捨て)。
///
/// # 契約
/// - 拒む: 数が深さに合わなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 不透明な色の並び @test(tiff_pages_are_decoded)
fn palette(page: &Page, depth: Depth) -> Result<Palette, Unread> {
    let colors = 1_usize.wrapping_shl(u32::from(depth.bits()));
    let values = page.numbers(320)?.filter(|values| values.len() == colors.saturating_mul(3)).ok_or(Unread::Unmeasured)?;
    let (reds, rest) = values.split_at_checked(colors).ok_or(Unread::Unmeasured)?;
    let (greens, blues) = rest.split_at_checked(colors).ok_or(Unread::Unmeasured)?;
    let high = |value: u32| (value / 257) & 0xff;
    let colors = reds.iter().zip(greens).zip(blues).map(|((&red, &green), &blue)| 0xff00_0000 | high(red).wrapping_shl(16) | high(green).wrapping_shl(8) | high(blue)).collect();
    Palette::custom(colors).ok_or(Unread::Unmeasured)
}

/// 正の数 `value` を単精度の桁数に丸める (偶数への丸め)。Windows は解像度を単精度で持つ。
///
/// # 契約
/// - 後: 仮数が 24 ビットの数 @test(resolutions_are_held_in_single_precision)
fn single_precision(value: f64) -> f64 {
    // Veltkamp の分け方。2 の 29 乗 + 1 を掛けて引くと、上の 24 ビットが残る。
    let spread = value * 536_870_913.0;
    spread - (spread - value)
}

/// 横と縦の解像度。両方の分数が 0 でないときだけ使い、単位が 3 なら 1 cm あたり。
///
/// # 契約
/// - 拒む: ほかの単位は `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 単精度に丸めた 1 インチの画素の数。無ければ 96 @test(tiff_pages_are_decoded) @test(resolutions_are_held_in_single_precision)
fn resolution(page: &Page) -> Result<[f64; 2], Unread> {
    let scale = match page.single(296, Some(2))? {
        1 | 2 => 1.0,
        3 => 2.54,
        _ => return Err(Unread::Unmeasured),
    };
    let whole = |ratio: Option<[u32; 2]>| ratio.filter(|[top, bottom]| *top != 0 && *bottom != 0).map(|[top, bottom]| single_precision(f64::from(top) / f64::from(bottom) * scale));
    match (whole(page.ratio(282)?), whole(page.ratio(283)?)) {
        (Some(across), Some(down)) => Ok([across, down]),
        _ => Ok([96.0; 2]),
    }
}

/// ページの絵。
///
/// # 契約
/// - 拒む: タイル、帯の数の違うページ、足りない帯、測っていない予測は `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 上の行から並ぶ画素 @test(tiff_pages_are_decoded)
pub(super) fn picture(data: &[u8], page: &Page) -> Result<Picture, Unread> {
    let layout = layout(page)?;
    let compression = Compression::of(page.single(259, Some(1))?)?;
    // 圧縮しない帯の予測の札は使わない。
    let differenced = match (compression, page.single(317, Some(1))?) {
        (Compression::Stored, 1 | 2) | (Compression::Lzw | Compression::Deflate | Compression::PackBits, 1) => false,
        (Compression::Lzw | Compression::Deflate, 2) if layout.bits == 8 => true,
        _ => return Err(Unread::Unmeasured),
    };
    let row = layout.size.width.checked_mul(layout.samples).and_then(|values| values.checked_mul(layout.bits)).map(|bits| bits.div_ceil(8)).ok_or(Unread::Unmeasured)?;
    let row = usize::try_from(row).map_err(|_| Unread::Unmeasured)?;
    let starts = page.numbers(273)?.ok_or(Unread::Unmeasured)?;
    let counts = page.numbers(279)?;
    let each = page.single(278, Some(layout.size.height))?.min(layout.size.height);
    if each == 0 || usize::try_from(layout.size.height.div_ceil(each)).ok() != Some(starts.len()) {
        return Err(Unread::Unmeasured);
    }
    let samples = usize::try_from(layout.samples).map_err(|_| Unread::Unmeasured)?;
    let mut rows = Rows::new(vec![0; row]);
    let mut y = 0_u32;
    for (index, &start) in starts.iter().enumerate() {
        let lines = layout.size.height.saturating_sub(y).min(each);
        let need = usize::try_from(lines).ok().and_then(|lines| lines.checked_mul(row)).ok_or(Unread::Unmeasured)?;
        let from = usize::try_from(start).ok().and_then(|start| data.get(start..)).ok_or(Unread::Unmeasured)?;
        // 圧縮しない帯の長さの札は使わない。
        let strip = if compression == Compression::Stored {
            from
        } else {
            let length = counts.and_then(|counts| counts.get(index)).and_then(|&count| usize::try_from(count).ok());
            length.and_then(|length| from.get(..length)).ok_or(Unread::Unmeasured)?
        };
        for line in compression.unpacked(strip, need)?.chunks(row) {
            let mut line = line.to_vec();
            if differenced {
                summed(&mut line, samples);
            }
            layout.turned.turn(&mut line);
            rows.put(y, line);
            y = y.saturating_add(1);
        }
    }
    Ok(Picture { size: layout.size, format: layout.format, resolution: resolution(page)?, palette: layout.palette, pixels: Ok(rows), reads: Reads::Once })
}

/// 左の画素との差で書いた行を戻す。`step` は一つの画素のバイト数。
///
/// # 契約
/// - 後: 左から順に足した値 @test(tiff_pages_are_decoded)
fn summed(row: &mut [u8], step: usize) {
    for at in step..row.len() {
        let left = at.checked_sub(step).and_then(|left| row.get(left)).copied().absent(Absent::PastEnd, 0);
        if let Some(byte) = row.get_mut(at) {
            *byte = byte.wrapping_add(left);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn resolutions_are_held_in_single_precision() {
        assert_eq!(super::single_precision(72.0 * 2.54).to_bits(), 0x4066_dc29_0000_0000);
        assert_eq!(super::single_precision(1000.0 / 7.0 * 2.54).to_bits(), 0x4076_adb6_e000_0000);
        assert_eq!(super::single_precision(1000.0 / 3.0).to_bits(), 0x4074_d555_6000_0000);
    }
}
