//! TGA の画素 (guest/d3dxtextga.golden で測った物)。
//!
//! 三色の 24 bit は X8R8G8B8、32 bit は A8R8G8B8、16・15 bit は A1R5G5B5・X1R5G5B5 のまま、灰色は L8、
//! 索引の物は索引とパレットにする。行は画素の並ぶ向きの指定に合わせて上から左へ並べ直す。

use sake_geom::Size;

use super::{Bitmap, Indexed, Unread};
use crate::load::Format;

#[cfg(test)]
mod tests;

/// 見出しのバイト数。
const HEADER: usize = 18;
/// 画素の並ぶ向きの、右から左と上から下。
const RIGHT: u8 = 0x10;
const TOP: u8 = 0x20;
/// 読める向きと透明度の桁の指定。上の 2 桁 (飛び越し) は扱わない。
const PLAIN: u8 = 0x3F;

/// 見出しから分かる、画素の読み方。
#[derive(Clone, Copy)]
struct Shape {
    /// 画像の大きさ。
    size: Size<u32>,
    /// ファイルの 1 画素のバイト数。
    step: usize,
    /// 行を詰めてあるか (種類 9・10・11)。
    packed: bool,
}

/// 5 bit の値を上の桁の繰り返しで 8 bit に広げる。
const fn widened(five: u16) -> u8 {
    let [low, _] = (five & 0x1F).to_le_bytes();
    (low << 3) | (low >> 2)
}

/// 色の表の 1 項目の ARGB。
const fn color(entry: &[u8]) -> Option<u32> {
    match *entry {
        [blue, green, red] => Some(u32::from_le_bytes([blue, green, red, 0xFF])),
        [blue, green, red, alpha] => Some(u32::from_le_bytes([blue, green, red, alpha])),
        [low, high] => {
            let word = u16::from_le_bytes([low, high]);
            let alpha = if word & 0x8000 == 0 { 0 } else { 0xFF };
            Some(u32::from_le_bytes([widened(word), widened(word >> 5), widened(word >> 10), alpha]))
        }
        _ => None,
    }
}

/// ファイルの順の画素。行を詰めた物は、行をまたぐ並びと足りない並びが `None`。
///
/// # 契約
/// - 拒む: 上の通りなら `None` @test(a_run_may_not_cross_a_row)
/// - 後: `width * height * step` バイト @test(unpacked_pixels_have_the_pictures_size)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn unpacked(mut rest: &[u8], Shape { size, step, packed }: Shape) -> Option<Vec<u8>> {
    let width = usize::try_from(size.width).ok()?;
    let height = usize::try_from(size.height).ok()?;
    let whole = width.checked_mul(height)?.checked_mul(step)?;
    if !packed {
        return rest.get(..whole).map(<[u8]>::to_vec);
    }
    let mut pixels = Vec::new();
    for _ in 0..height {
        let mut left = width;
        while left > 0 {
            let (&head, after) = rest.split_first()?;
            let count = usize::from(head & 0x7F).checked_add(1)?;
            left = left.checked_sub(count)?;
            let repeated = head & 0x80 != 0;
            let length = if repeated { step } else { count.checked_mul(step)? };
            let (run, tail) = after.split_at_checked(length)?;
            for _ in 0..if repeated { count } else { 1 } {
                pixels.extend_from_slice(run);
            }
            rest = tail;
        }
    }
    Some(pixels)
}

/// ファイルの順の画素を、上の行から左へ並ぶ順にする。
fn placed(pixels: &[u8], Shape { size, step, .. }: Shape, directions: u8) -> Option<Vec<u8>> {
    let row = usize::try_from(size.width).ok()?.checked_mul(step)?;
    let mut rows: Vec<&[u8]> = pixels.chunks_exact(row).collect();
    if directions & TOP == 0 {
        rows.reverse();
    }
    let mut placed = Vec::with_capacity(pixels.len());
    for row in rows {
        if directions & RIGHT == 0 {
            placed.extend_from_slice(row);
        } else {
            for pixel in row.chunks_exact(step).rev() {
                placed.extend_from_slice(pixel);
            }
        }
    }
    Some(placed)
}

/// `data` の画素。
///
/// # 契約
/// - 拒む: 画素が足りないか、行をまたぐ並びは `Broken`。飛び越し、15 bit の色の表、256 個を超える色の表は `Unmeasured` @test(a_run_may_not_cross_a_row) @test(sake::guests d3dxtextga::the_default_host_matches_windows)
/// - 後: 上の行から左へ並ぶ画素 @test(sake::guests d3dxtextga::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn decode(data: &[u8]) -> Result<Bitmap, Unread> {
    let (&[identifier, mapped, kind, first_low, first_high, low, high, entry, _, _, _, _, w0, w1, h0, h1, depth, directions], after) = data.split_first_chunk::<HEADER>().ok_or(Unread::Broken)?;
    if directions & !PLAIN != 0 {
        return Err(Unread::Unmeasured);
    }
    let after = after.get(usize::from(identifier)..).ok_or(Unread::Broken)?;
    let entry_bytes = usize::from(entry.div_ceil(8));
    let entries = usize::from(u16::from_le_bytes([low, high]));
    let map_bytes = if mapped == 0 { 0 } else { entries.checked_mul(entry_bytes).ok_or(Unread::Broken)? };
    let (map, body) = after.split_at_checked(map_bytes).ok_or(Unread::Broken)?;
    let shape = Shape {
        size: Size { width: u32::from(u16::from_le_bytes([w0, w1])), height: u32::from(u16::from_le_bytes([h0, h1])) },
        step: usize::from(depth.div_ceil(8)),
        packed: kind >= 9,
    };
    let pixels = unpacked(body, shape).and_then(|pixels| placed(&pixels, shape, directions)).ok_or(Unread::Broken)?;
    let (format, bytes) = match (kind, depth) {
        (1 | 9, 8) => {
            let first = usize::from(u16::from_le_bytes([first_low, first_high]));
            if entry == 15 || first.checked_add(entries).is_none_or(|end| end > 256) || entry_bytes == 0 {
                return Err(Unread::Unmeasured);
            }
            let mut colors = vec![u32::MAX; first];
            for bytes in map.chunks_exact(entry_bytes) {
                colors.push(color(bytes).ok_or(Unread::Unmeasured)?);
            }
            let indexed = Indexed::new(&colors, pixels);
            return Ok(Bitmap { format: Format::A8R8G8B8, bytes: indexed.expanded(), indexed: Some(indexed), blocks: None });
        }
        (2 | 10, 15) => (Format::X1R5G5B5, pixels),
        // 透明度の桁がどの画素も 0 なら X1R5G5B5 として読む (guest/d3dxloadfile.golden)。
        (2 | 10, 16) if pixels.as_chunks::<2>().0.iter().all(|word| u16::from_le_bytes(*word) & 0x8000 == 0) => (Format::X1R5G5B5, pixels),
        (2 | 10, 16) => (Format::A1R5G5B5, pixels),
        (2 | 10, 24) => (Format::X8R8G8B8, pixels.as_chunks::<3>().0.iter().flat_map(|&[blue, green, red]| [blue, green, red, 0]).collect()),
        (2 | 10, 32) => (Format::A8R8G8B8, pixels),
        (3 | 11, 8) => (Format::L8, pixels),
        _ => return Err(Unread::Unmeasured),
    };
    Ok(Bitmap { format, bytes, indexed: None, blocks: None })
}
