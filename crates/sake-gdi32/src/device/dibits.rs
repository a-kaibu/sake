//! DIB セクションか装置のビットマップと、ゲストのバッファの間で走査線を写す。
//! 走査線の番号は下から、メモリの行は高さの符号に従う。部分転送のバッファは写す行だけを詰める。

use sake_gdi32_core::measures::{high_word, table_colors};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use super::{BI_BITFIELDS, DEFAULT_ENTRIES, DIB_RGB_COLORS, HEADER_LEN, header_word};
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::unsupported;
use crate::Dib;
use crate::api::BI_RGB;
use sake_gdi32_core::brushing::transferred;
use crate::surface::{Depth, Layout, Quad, from_raw};
use sake_geom::{Point, Size};
use sake::win::pixels::Masks;
use sake::win::{Env, Reply, state};
use sake_gdi32_core::dibits::{Asked, Scanlines, cube_quad, piece, quad_bytes, transfer_rows};
pub(super) use sake_gdi32_core::dibits::Direction;
use kome::ProcessId;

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
fn default_table(count: usize) -> Vec<Quad> {
    let entry = |word: &u32| {
        let [red, green, blue, _] = word.to_le_bytes();
        Quad { red, green, blue, reserved: 0 }
    };
    let system = |i: usize| DEFAULT_ENTRIES.get(i).map(entry);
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
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, &[u8], Layout, &[Quad]) -> Result<(), End>)]
fn write_info(process: ProcessId, env: &mut Env<'_>, info: u32, header: &[u8], layout: Layout, palette: &[Quad]) -> Result<(), End> {
    let fields = [layout.bytes(), header_word(header, 24), header_word(header, 28), 0, 0];
    let mut data: Vec<u8> = fields.into_iter().flat_map(u32::to_le_bytes).collect();
    if header_word(header, 16) == BI_BITFIELDS {
        data.extend(masks(layout.depth()));
    } else {
        data.extend(palette.iter().flat_map(|q| q.bytes()));
    }
    let addr = info.checked_add(20).ok_or(unsupported("GetDIBits", Gdi32Case::UnwritableBitmapInfo))?;
    abi::write_bytes(process, env, Va::new(addr), &data).or_unsupported("GetDIBits", Gdi32Case::UnwritableBitmapInfo)?;
    Ok(())
}

/// BITMAPINFOHEADER と後続のマスク・色表を解釈する。GetDIBits はマスクと色表を返す側。
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, &Image, Direction, u32) -> Result<(Layout, Vec<Quad>), End>)]
fn buffer(process: ProcessId, env: &mut Env<'_>, api: &'static str, image: &Image<'_>, direction: Direction, info: u32) -> Result<(Layout, Vec<Quad>), End> {
    let header = abi::read_vec(process, env, Va::new(info), HEADER_LEN).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    let width = header_word(&header, 4);
    let height = header_word(&header, 8).cast_signed();
    let format = header_word(&header, 12);
    let compression = header_word(&header, 16);
    let bad_format = unsupported(api, Gdi32Case::FormMismatch);
    if width != image.layout.width() || format & 0xffff != 1 {
        return Err(bad_format);
    }
    if height == 0 {
        return Err(unsupported(api, Gdi32Case::ZeroHeightForm));
    }
    let table = info.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
    let depth = match (compression, high_word(format)) {
        (BI_RGB, bits) => Depth::from_bits(bits),
        (BI_BITFIELDS, 16) if direction == Direction::Read => {
            Some(if image.layout.depth() == Depth::Rgb565 { Depth::Rgb565 } else { Depth::Rgb555 })
        }
        (BI_BITFIELDS, 16) => {
            let bytes = abi::read_vec(process, env, Va::new(table), 12).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
            if bytes == masks(Depth::Rgb565) {
                Some(Depth::Rgb565)
            } else if bytes == masks(Depth::Rgb555) {
                Some(Depth::Rgb555)
            } else {
                return Err(unsupported(api, Gdi32Case::MaskNot555Or565));
            }
        }
        _ => None,
    };
    let layout = depth.and_then(|d| Layout::new(Size { width: width.cast_signed(), height }, d)).ok_or(bad_format)?;
    let depth = layout.depth();
    let (from, to) = match direction {
        Direction::Read => (image.layout.depth(), depth),
        Direction::Write => (depth, image.layout.depth()),
    };
    if direction == Direction::Read && from.bits() > 8 && to == Depth::Indexed8 {
        return Err(unsupported(api, Gdi32Case::TrueColorTo8BitPalette));
    }
    let palette = if depth.bits() <= 8 {
        let cap = table_colors(depth).ok_or(state("色表の無い深さ"))?;
        let used = header_word(&header, 32);
        let count = if used == 0 { cap } else { used };
        if count > cap {
            return Err(unsupported(api, Gdi32Case::ColorsBeyondBitCount));
        }
        if direction == Direction::Write {
            let bytes = abi::read_vec(process, env, Va::new(table), quad_bytes(count)).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        } else {
            let mut colors = if depth == image.layout.depth() { image.palette.to_vec() } else { default_table(host_len(cap)) };
            colors.truncate(host_len(count));
            colors
        }
    } else {
        Vec::new()
    };
    if direction == Direction::Read {
        write_info(process, env, info, &header, layout, &palette)?;
    }
    Ok((layout, palette))
}

/// # 契約
/// - 拒む: DIB_PAL_COLORS、無効な形式、読めないか書けないメモリ、色表にない番号、直の色から 8 ビットの色表へ読む GetDIBits、`transferred` の拒む色は End
/// - 後: 両側の形式と行の向きに従って画素を写す。Get は 0 行でも 1、上から下の Set は指定行数を返す。行末の余白と最後のバイトの未使用ビットは、Get なら 0 にし、Set なら保つ @test(sake::guests dibpad::the_default_host_matches_windows) @test(sake::guests ddbbits::the_default_host_matches_windows)
/// - 順序: GetDIBits は見出しに続く色表またはマスクを書いてから画素を写す
#[flux_rs::spec(fn(ProcessId, &mut Env, &Image, Direction, [u32; 5]) -> Result<Reply, End>)]
pub(super) fn copy(process: ProcessId, env: &mut Env<'_>, image: &Image<'_>, direction: Direction, [start, lines, bits, info, usage]: [u32; 5]) -> Result<Reply, End> {
    let api = match direction { Direction::Read => "GetDIBits", Direction::Write => "SetDIBits" };
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let (layout, colors) = buffer(process, env, api, image, direction, info)?;
    let (count, rows) = transfer_rows(direction, layout, Asked { height: image.layout.height(), start, lines });
    let (base, host) = match &image.store {
        Store::Guest(bits) => (bits.get(), None),
        Store::Host(bytes) => (0, Some(bytes)),
    };
    if host.is_some() && direction == Direction::Write {
        return Err(state("装置のビットマップへ写す走査線"));
    }
    let section = Scanlines { bits: base, layout: image.layout, rows: image.layout.height(), start };
    let memory = Scanlines { bits, layout, rows, start: 0 };
    let ((src, source), (dst, target)) = match direction {
        Direction::Read => ((section, image.palette), (memory, colors.as_slice())),
        Direction::Write => ((memory, colors.as_slice()), (section, image.palette)),
    };
    let width = layout.width();
    let input = src.layout.span(0, 0..width).ok_or(state("行の長さ"))?;
    let output = dst.layout.span(0, 0..width).ok_or(state("行の長さ"))?;
    let (from, to) = (src.layout.depth(), dst.layout.depth());
    let same = from == to && source == target;
    for j in 0..count {
        let from_at = src.address(j).ok_or(state("画素の場所"))?;
        let bytes = match host {
            Some(rows) => {
                rows.get(piece(from_at, host_len(input.len))).ok_or(state("装置のビットマップの行"))?.to_vec()
            }
            None => abi::read_vec(process, env, Va::new(from_at), host_len(input.len)).or_unsupported(api, Gdi32Case::UnreadablePixelMemory)?,
        };
        let address = dst.address(j).ok_or(state("画素の場所"))?;
        let result = if same && !to.packed() {
            let mut row = bytes;
            if direction == Direction::Read {
                row.resize(host_len(layout.stride()), 0);
            }
            row
        } else {
            let mut row = match direction {
                Direction::Read => vec![0; host_len(layout.stride())],
                Direction::Write if to.packed() => abi::read_vec(process, env, Va::new(address), host_len(output.len)).or_unsupported(api, Gdi32Case::UnreadablePixelMemory)?,
                Direction::Write => vec![0; host_len(output.len)],
            };
            for x in 0..width {
                let raw = input.get(&bytes, Point { x, y: 0 }).ok_or(state("画素の位置"))?;
                let value = if same {
                    raw
                } else {
                    let rgb = from_raw(raw, from, source).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
                    transferred(rgb, from, to, target).map_err(|case| unsupported(api, case))?
                };
                output.put(&mut row, Point { x, y: 0 }, value).ok_or(state("画素の位置"))?;
            }
            row
        };
        abi::write_bytes(process, env, Va::new(address), &result).or_unsupported(api, Gdi32Case::UnwritablePixelMemory)?;
    }
    Ok(Reply::Return(if direction == Direction::Read { count.max(1) } else { rows }))
}
