//! BMP と、見出し (BITMAPFILEHEADER) の無い DIB の画素 (guest/d3dxtexfile.golden、d3dxtexres.golden、d3dxtexbmp.golden で測った物)。

use super::{Bitmap, Indexed, packed, rle};
use crate::image::{FileFormat, Info};
use crate::load::Format;

/// BITMAPFILEHEADER の大きさ。
const FILE_HEADER: usize = 14;
/// BITMAPCOREHEADER の大きさ。
const CORE: u32 = 12;
/// BITMAPINFOHEADER の大きさ。
const PLAIN: u32 = 40;
/// BITMAPV4HEADER と BITMAPV5HEADER の大きさ。
const V4: u32 = 108;
const V5: u32 = 124;
/// 索引の画像の色の数の最大 (8 ビット)。
const COLORS: u32 = 256;

/// 画素の詰め方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Packing {
    /// そのまま (色の欄のある物も)。
    Rows,
    /// RLE8 か RLE4。
    Runs,
}

/// 見出しから読んだ画素の並び。
struct Layout {
    bits: u8,
    packing: Packing,
    top_down: bool,
    /// パレットの一色のバイト数。
    entry: usize,
    /// パレットの色の数。
    colors: u32,
    /// 見出しのバイト数。
    header: usize,
}

/// `header` から始まる DIB の画素の並び。扱う形でなければ `None`。
fn layout(header: &[u8]) -> Option<Layout> {
    let word = |at: usize| Some(u32::from_le_bytes(*header.get(at..)?.first_chunk()?));
    let half = |at: usize| Some(u16::from_le_bytes(*header.get(at..)?.first_chunk()?));
    let size = word(0)?;
    let (bits, compression, top_down, used, entry) = match size {
        CORE => (half(10)?, 0, half(6)?.cast_signed() < 0, 0, 3),
        PLAIN | V4 | V5 => (half(14)?, word(16)?, word(8)?.cast_signed() < 0, word(32)?, 4),
        _ => return None,
    };
    let bits = u8::try_from(bits).ok()?;
    let packing = match (compression, bits) {
        (0, 1 | 4 | 8 | 16 | 24 | 32) => Packing::Rows,
        (3, 16 | 32) if size != PLAIN => Packing::Rows,
        (1, 8) | (2, 4) if !top_down => Packing::Runs,
        _ => return None,
    };
    let colors = match (bits, used) {
        (1 | 4 | 8, 0) => 1u32.unbounded_shl(u32::from(bits)),
        (1 | 4 | 8, used @ 1..=COLORS) => used,
        (1 | 4 | 8, _) => return None,
        _ => 0,
    };
    Some(Layout { bits, packing, top_down, entry, colors, header: usize::try_from(size).ok()? })
}

/// 上の行から並べて詰めた画素の行。
fn rows(data: &[u8], start: usize, width: usize, height: usize, layout: &Layout) -> Option<Vec<u8>> {
    let line = width.checked_mul(usize::from(layout.bits))?;
    let row = line.div_ceil(8);
    let stride = line.div_ceil(32).checked_mul(4)?;
    let mut bytes = Vec::new();
    for y in 0..height {
        let stored = if layout.top_down { y } else { height.checked_sub(y)?.checked_sub(1)? };
        let from = start.checked_add(stride.checked_mul(stored)?)?;
        let found = data.get(from..from.checked_add(row)?)?;
        if layout.bits <= 8 {
            bytes.extend(packed::unpack(found, layout.bits, width)?);
        } else {
            bytes.extend_from_slice(found);
        }
    }
    Some(bytes)
}

/// `entry` バイトごとの B・G・R (と予備) の色の並び `palette` を、索引 `indices` で引いた画素。
fn paletted(palette: &[u8], entry: usize, indices: Vec<u8>) -> Bitmap {
    let colors: Vec<u32> = palette
        .chunks_exact(entry)
        .filter_map(|color| color.first_chunk::<3>())
        .map(|&[blue, green, red]| u32::from_le_bytes([blue, green, red, u8::MAX]))
        .collect();
    let indexed = Indexed::new(&colors, indices);
    let bytes = indexed.expanded().as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [blue, green, red, 0]).collect();
    Bitmap { format: Format::X8R8G8B8, bytes, indexed: Some(indexed), blocks: None }
}

/// `info` の読んだ BMP か DIB の画素。扱う形でなければ `None`。
///
/// 8 ビット以下はパレットを引いた X8R8G8B8 (X の桁は 0) で、索引と、透明度を全て不透明にしたパレットを持つ。16 と
/// 32 ビットはファイルの画素のまま、24 ビットは X8R8G8B8。
pub(super) fn decode(data: &[u8], info: Info) -> Option<Bitmap> {
    let base = if info.file == FileFormat::Dib { 0 } else { FILE_HEADER };
    let header = data.get(base..)?;
    let layout = layout(header)?;
    let width = usize::try_from(info.width).ok()?;
    let height = usize::try_from(info.height).ok()?;
    let entries = usize::try_from(layout.colors).ok()?.checked_mul(layout.entry)?;
    let palette = header.get(layout.header..layout.header.checked_add(entries)?)?;
    let after = base.checked_add(layout.header)?.checked_add(entries)?;
    // BMP の画素の始まりは bfOffBits が指すが、見出しとパレットより前にはしない。
    let start = if info.file == FileFormat::Dib { after } else { usize::try_from(u32::from_le_bytes(*data.get(10..)?.first_chunk()?)).ok()?.max(after) };
    let pixels = match layout.packing {
        Packing::Rows => rows(data, start, width, height, &layout)?,
        Packing::Runs => rle::decode(data.get(start..)?, layout.bits == 4, width, height)?,
    };
    match layout.bits {
        1 | 4 | 8 => Some(paletted(palette, layout.entry, pixels)),
        24 => Some(Bitmap { format: Format::X8R8G8B8, bytes: pixels.as_chunks::<3>().0.iter().flat_map(|&[blue, green, red]| [blue, green, red, 0]).collect(), indexed: None, blocks: None }),
        _ => Some(Bitmap { format: Format::from_code(info.format)?, bytes: pixels, indexed: None, blocks: None }),
    }
}
