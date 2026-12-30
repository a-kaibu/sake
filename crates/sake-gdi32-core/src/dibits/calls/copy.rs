//! DIB セクションか装置のビットマップと、ゲストのバッファの間で走査線を写す。
//! 走査線の番号は下から、メモリの行は高さの符号に従う。部分転送のバッファは写す行だけを詰める。

use sake_core::end::Broken;
use sake_geom::{Point, Size};
use sake_raster::pixels::Masks;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::super::{Asked, Direction, Scanlines, cube_quad, piece, quad_bytes, transfer_rows};
use crate::brushing::transferred;
use crate::cases::Gdi32Case;
use crate::making::header_word;
use crate::measures::{high_word, table_colors};
use crate::state::Dib;
use crate::surface::{Depth, Layout, Quad, from_raw};
use sake_num::host_len;

/// BITMAPINFOHEADER のバイト数。
pub(super) const HEADER_LEN: usize = 40;
/// `DIB_RGB_COLORS`。
pub(super) const DIB_RGB_COLORS: u32 = 0;
/// `BI_RGB`。
const BI_RGB: u32 = 0;
/// `BI_BITFIELDS`。
pub(super) const BI_BITFIELDS: u32 = 3;

/// 扱わない理由で止まる。
pub(super) fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
pub(super) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 転送するビットマップの画素の在りか。
pub(super) enum Store {
    /// DIB セクションの、ゲストのメモリの先頭。
    Guest(Va),
    /// 装置のビットマップから作った行の並び (読むだけ)。
    Host(Vec<u8>),
}

/// 転送するビットマップ。
pub(super) struct Image<'a> {
    /// 画素の在りか。
    pub(super) store: Store,
    /// 行の並びと形式。
    pub(super) layout: Layout,
    /// 色表。
    pub(super) palette: &'a [Quad],
}

impl<'a> From<&'a Dib> for Image<'a> {
    fn from(dib: &'a Dib) -> Image<'a> {
        Image { store: Store::Guest(dib.bits), layout: dib.layout, palette: &dib.palette }
    }
}

/// GetDIBits の色表。元が同じビット数なら元の表、異なる場合は Windows の標準色
/// (kikizake pixel-32)。8 ビットの中央 236 色は赤 3、緑 3、青 2 ビットの格子。
fn default_table(stock: &[u32], count: usize) -> Vec<Quad> {
    let entry = |word: &u32| {
        let [red, green, blue, _] = word.to_le_bytes();
        Quad { red, green, blue, reserved: 0 }
    };
    let system = |i: usize| stock.get(i).map(entry);
    match count {
        2 => [0, 19].into_iter().filter_map(system).collect(),
        16 => (0..7).chain([12, 7]).chain(13..20).filter_map(system).collect(),
        256 => (0u8..=255).filter_map(|i| match i {
            0..=9 => system(usize::from(i)),
            246..=255 => system(usize::from(i.saturating_sub(236))),
            _ => Some(cube_quad(i)),
        }).collect(),
        _ => Vec::new(),
    }
}

/// 色マスクを見出しに続く 3 DWORD にする。
fn masks(depth: Depth) -> Vec<u8> {
    let masks = if depth == Depth::Rgb565 { Masks::RGB565 } else { Masks::RGB555 };
    masks.bitfields().to_vec()
}

/// GetDIBits の画素取得時には画像全体のバイト数を返し、色数の二欄を 0 にする。
fn write_info(guest: &mut Guest<'_>, info: u32, header: &[u8], layout: Layout, palette: &[Quad]) -> Result<(), Halt> {
    let fields = [layout.bytes(), header_word(header, 24), header_word(header, 28), 0, 0];
    let mut data: Vec<u8> = fields.into_iter().flat_map(u32::to_le_bytes).collect();
    if header_word(header, 16) == BI_BITFIELDS {
        data.extend(masks(layout.depth()));
    } else {
        data.extend(palette.iter().flat_map(|q| q.bytes()));
    }
    let unwritable = || refused(Gdi32Case::UnwritableBitmapInfo);
    let addr = info.checked_add(20).ok_or_else(unwritable)?;
    guest.write(Va::new(addr), &data).map_err(|_| unwritable())
}

/// BITMAPINFOHEADER と後続のマスク・色表を解釈する。GetDIBits はマスクと色表を返す側。
fn buffer(guest: &mut Guest<'_>, image: &Image<'_>, stock: &[u32], direction: Direction, info: u32) -> Result<(Layout, Vec<Quad>), Halt> {
    let unreadable = || refused(Gdi32Case::UnreadableBitmapInfo);
    let header = guest.read_vec(Va::new(info), HEADER_LEN).map_err(|_| unreadable())?;
    if header_word(&header, 0) != 40 {
        return Err(refused(Gdi32Case::OtherInfoHeader));
    }
    let width = header_word(&header, 4);
    let height = header_word(&header, 8).cast_signed();
    let format = header_word(&header, 12);
    let compression = header_word(&header, 16);
    let bad_format = || refused(Gdi32Case::FormMismatch);
    if width != image.layout.width() || format & 0xffff != 1 {
        return Err(bad_format());
    }
    if height == 0 {
        return Err(refused(Gdi32Case::ZeroHeightForm));
    }
    let table = info.checked_add(40).ok_or_else(unreadable)?;
    let depth = match (compression, high_word(format)) {
        (BI_RGB, bits) => Depth::from_bits(bits),
        (BI_BITFIELDS, 16) if direction == Direction::Read => {
            Some(if image.layout.depth() == Depth::Rgb565 { Depth::Rgb565 } else { Depth::Rgb555 })
        }
        (BI_BITFIELDS, 16) => {
            let bytes = guest.read_vec(Va::new(table), 12).map_err(|_| unreadable())?;
            if bytes == masks(Depth::Rgb565) {
                Some(Depth::Rgb565)
            } else if bytes == masks(Depth::Rgb555) {
                Some(Depth::Rgb555)
            } else {
                return Err(refused(Gdi32Case::MaskNot555Or565));
            }
        }
        _ => None,
    };
    let layout = depth.and_then(|d| Layout::new(Size { width: width.cast_signed(), height }, d)).ok_or_else(bad_format)?;
    let depth = layout.depth();
    let (from, to) = match direction {
        Direction::Read => (image.layout.depth(), depth),
        Direction::Write => (depth, image.layout.depth()),
    };
    if direction == Direction::Read && from.bits() > 8 && to == Depth::Indexed8 {
        return Err(refused(Gdi32Case::TrueColorTo8BitPalette));
    }
    let palette = if depth.bits() <= 8 {
        let cap = table_colors(depth).ok_or_else(|| broken("色表の無い深さ"))?;
        let used = header_word(&header, 32);
        let count = if used == 0 { cap } else { used };
        if count > cap {
            return Err(refused(Gdi32Case::ColorsBeyondBitCount));
        }
        if direction == Direction::Write {
            let bytes = guest.read_vec(Va::new(table), quad_bytes(count)).map_err(|_| unreadable())?;
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        } else {
            let mut colors = if depth == image.layout.depth() { image.palette.to_vec() } else { default_table(stock, host_len(cap)) };
            colors.truncate(host_len(count));
            colors
        }
    } else {
        Vec::new()
    };
    if direction == Direction::Read {
        write_info(guest, info, &header, layout, &palette)?;
    }
    Ok((layout, palette))
}

/// # 契約
/// - 拒む: DIB_PAL_COLORS、無効な形式、読めないか書けないメモリ、色表にない番号、直の色から 8 ビットの色表へ読む GetDIBits、`transferred` の拒む色は扱わない
/// - 後: 両側の形式と行の向きに従って画素を写す。Get は 0 行でも 1、上から下の Set は指定行数を返す。行末の余白と最後のバイトの未使用ビットは、Get なら 0 にし、Set なら保つ @test(sake::guests dibpad::the_default_host_matches_windows) @test(sake::guests ddbbits::the_default_host_matches_windows)
/// - 順序: GetDIBits は見出しに続く色表またはマスクを書いてから画素を写す
pub(super) fn copy(guest: &mut Guest<'_>, image: &Image<'_>, stock: &[u32], direction: Direction, [start, lines, bits, info, usage]: [u32; 5]) -> Result<Answer, Halt> {
    if usage != DIB_RGB_COLORS {
        return Err(refused(Gdi32Case::DibPalColors));
    }
    let (layout, colors) = buffer(guest, image, stock, direction, info)?;
    let (count, rows) = transfer_rows(direction, layout, Asked { height: image.layout.height(), start, lines });
    let (base, host) = match &image.store {
        Store::Guest(bits) => (bits.get(), None),
        Store::Host(bytes) => (0, Some(bytes)),
    };
    if host.is_some() && direction == Direction::Write {
        return Err(broken("装置のビットマップへ写す走査線"));
    }
    let section = Scanlines { bits: base, layout: image.layout, rows: image.layout.height(), start };
    let memory = Scanlines { bits, layout, rows, start: 0 };
    let ((src, source), (dst, target)) = match direction {
        Direction::Read => ((section, image.palette), (memory, colors.as_slice())),
        Direction::Write => ((memory, colors.as_slice()), (section, image.palette)),
    };
    let width = layout.width();
    let input = src.layout.span(0, 0..width).ok_or_else(|| broken("行の長さ"))?;
    let output = dst.layout.span(0, 0..width).ok_or_else(|| broken("行の長さ"))?;
    let (from, to) = (src.layout.depth(), dst.layout.depth());
    let same = from == to && source == target;
    for j in 0..count {
        let from_at = src.address(j).ok_or_else(|| broken("画素の場所"))?;
        let bytes = match host {
            Some(rows) => {
                rows.get(piece(from_at, host_len(input.len))).ok_or_else(|| broken("装置のビットマップの行"))?.to_vec()
            }
            None => guest.read_vec(Va::new(from_at), host_len(input.len)).map_err(|_| refused(Gdi32Case::UnreadablePixelMemory))?,
        };
        let address = dst.address(j).ok_or_else(|| broken("画素の場所"))?;
        let result = if same && !to.packed() {
            let mut row = bytes;
            if direction == Direction::Read {
                row.resize(host_len(layout.stride()), 0);
            }
            row
        } else {
            let mut row = match direction {
                Direction::Read => vec![0; host_len(layout.stride())],
                Direction::Write if to.packed() => guest.read_vec(Va::new(address), host_len(output.len)).map_err(|_| refused(Gdi32Case::UnreadablePixelMemory))?,
                Direction::Write => vec![0; host_len(output.len)],
            };
            for x in 0..width {
                let raw = input.get(&bytes, Point { x, y: 0 }).ok_or_else(|| broken("画素の位置"))?;
                let value = if same {
                    raw
                } else {
                    let rgb = from_raw(raw, from, source).ok_or_else(|| refused(Gdi32Case::PixelOutsideColorTable))?;
                    transferred(rgb, from, to, target).map_err(refused)?
                };
                output.put(&mut row, Point { x, y: 0 }, value).ok_or_else(|| broken("画素の位置"))?;
            }
            row
        };
        guest.write(Va::new(address), &result).map_err(|_| refused(Gdi32Case::UnwritablePixelMemory))?;
    }
    Ok(Answer::new(if direction == Direction::Read { count.max(1) } else { rows }))
}
