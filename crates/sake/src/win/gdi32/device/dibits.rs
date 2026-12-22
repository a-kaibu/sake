//! DIB セクションか装置のビットマップと、ゲストのバッファの間で走査線を写す。
//! 走査線の番号は下から、メモリの行は高さの符号に従う。部分転送のバッファは写す行だけを詰める。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::{BI_BITFIELDS, DEFAULT_ENTRIES, DIB_RGB_COLORS, HEADER_LEN, header_word};
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::unsupported;
use crate::win::gdi32::Dib;
use crate::win::gdi32::api::BI_RGB;
use crate::win::gdi32::surface::{Depth, Layout, Quad, from_raw, to_raw};
use crate::win::pixels::Masks;
use crate::win::{Env, Reply, state};
use kome::ProcessId;

/// 転送の向き。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    /// GetDIBits。
    Read,
    /// SetDIBits。
    Write,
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

/// # 契約
/// - 後: 実際に写す行数とバッファ内の行数。上から下の SetDIBits は、指定行数が残りの高さを超えてもバッファの最後の行から数える @test(all_scanline_orders_and_offsets) @kani(gdi_dibits_rows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Direction, Layout, u32, u32, u32) -> (u32, u32))]
pub(super) fn transfer_rows(direction: Direction, buffer: Layout, height: u32, start: u32, lines: u32) -> (u32, u32) {
    let count = lines.min(height.saturating_sub(start));
    let rows = if direction == Direction::Write && buffer.top_down() { lines } else { count };
    (count, rows)
}

/// 走査線 j のバイト位置。行の末尾の余白は位置の計算にだけ含める。
///
/// # 契約
/// - 拒む: 行の範囲外か、位置が収まらなければ None
/// - 後: 上向きの並びなら j 行目、上から下の並びなら rows-1-j 行目の先頭 @test(all_scanline_orders_and_offsets)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Layout, u32, u32) -> Option<u32>)]
fn row_offset(layout: Layout, rows: u32, j: u32) -> Option<u32> {
    let reversed = rows.checked_sub(j.checked_add(1)?)?;
    let index = if layout.top_down() { reversed } else { j };
    index.checked_mul(layout.stride())
}

/// GetDIBits の色表。元が同じビット数なら元の表、異なる場合は Windows の標準色
/// (kikizake pixel-32)。8 ビットの中央 236 色は赤 3、緑 3、青 2 ビットの格子。
///
/// # 契約
/// - 後: 色数 2・16・256 のときの既定の色表、その他は空
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(usize) -> Vec<Quad>)]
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
            _ => Some(Quad { red: i << 5, green: (i & 0x38) << 2, blue: i & 0xc0, reserved: 0 }),
        }).collect(),
        _ => Vec::new(),
    }
}

/// # 契約
/// - 後: 色マスクを見出しに続く 3 DWORD にする
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Depth) -> Vec<u8>)]
fn masks(depth: Depth) -> Vec<u8> {
    let masks = if depth == Depth::Rgb565 { Masks::RGB565 } else { Masks::RGB555 };
    masks.bitfields().to_vec()
}

/// GetDIBits の画素取得時には画像全体のバイト数を返し、色数の二欄を 0 にする。
///
/// # 契約
/// - 拒む: 見出しの末尾と色表を書けないときは End
/// - 後: 解像度の二欄は保ち、BI_BITFIELDS ならマスク、色表形式ならパレットも返す
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
///
/// # 契約
/// - 拒む: 読めない見出し、幅の不一致、無効な高さ・形式・色表は End
/// - 後: バッファの行の並びと色表。16 ビットの BI_BITFIELDS で読むときは元の 565 を保ち、他は 555
/// - 変える: env
/// - 失敗: 変えうる env — メモリを借りる。見出しを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
    let depth = match (compression, u16::try_from(format >> 16).unwrap_or(0)) {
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
    let layout = depth.and_then(|d| Layout::new(width.cast_signed(), height, d)).ok_or(bad_format)?;
    let depth = layout.depth();
    let (from, to) = match direction {
        Direction::Read => (image.layout.depth(), depth),
        Direction::Write => (depth, image.layout.depth()),
    };
    if from.bits() > 8 && to == Depth::Indexed8 {
        return Err(unsupported(api, Gdi32Case::TrueColorTo8BitPalette));
    }
    let palette = if depth.bits() <= 8 {
        let cap = 1u32 << depth.bits();
        let used = header_word(&header, 32);
        let count = if used == 0 { cap } else { used };
        if count > cap {
            return Err(unsupported(api, Gdi32Case::ColorsBeyondBitCount));
        }
        if direction == Direction::Write {
            let bytes = abi::read_vec(process, env, Va::new(table), host_len(count.saturating_mul(4))).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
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

/// DIB の走査線の片側。
struct Plane {
    /// 画素の先頭。
    bits: u32,
    /// 行の幅、形式と向き。
    layout: Layout,
    /// メモリに並ぶ行数。
    rows: u32,
    /// 最初に写す走査線の番号。
    start: u32,
}

impl Plane {
    /// # 契約
    /// - 拒む: 番地が収まらないときは End
    /// - 後: 転送中の j 行目の番地
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u32, End>)]
    fn address(&self, j: u32) -> Result<u32, End> {
        self.start.checked_add(j).and_then(|line| row_offset(self.layout, self.rows, line))
            .and_then(|offset| self.bits.checked_add(offset)).ok_or(state("画素の場所"))
    }
}

/// # 契約
/// - 拒む: DIB_PAL_COLORS、無効な形式、読めないか書けないメモリ、色表にない番号、真の色から 8 ビットへの変換は End
/// - 後: 両側の形式と行の向きに従って画素を写す。Get は 0 行でも 1、上から下の Set は指定行数を返す。行末の余白と最後のバイトの未使用ビットは、Get なら 0 にし、Set なら保つ @test(sake::guests dibpad::the_default_host_matches_windows) @test(sake::guests ddbbits::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 色表と画素を書く途中で止まる
/// - 順序: GetDIBits は見出しに続く色表またはマスクを書いてから画素を写す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &Image, Direction, [u32; 5]) -> Result<Reply, End>)]
pub(super) fn copy(process: ProcessId, env: &mut Env<'_>, image: &Image<'_>, direction: Direction, [start, lines, bits, info, usage]: [u32; 5]) -> Result<Reply, End> {
    let api = match direction { Direction::Read => "GetDIBits", Direction::Write => "SetDIBits" };
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let (layout, colors) = buffer(process, env, api, image, direction, info)?;
    let (count, rows) = transfer_rows(direction, layout, image.layout.height(), start, lines);
    let (base, host) = match &image.store {
        Store::Guest(bits) => (bits.get(), None),
        Store::Host(bytes) => (0, Some(bytes)),
    };
    if host.is_some() && direction == Direction::Write {
        return Err(state("装置のビットマップへ写す走査線"));
    }
    let section = Plane { bits: base, layout: image.layout, rows: image.layout.height(), start };
    let memory = Plane { bits, layout, rows, start: 0 };
    let ((src, source), (dst, target)) = match direction {
        Direction::Read => ((section, image.palette), (memory, colors.as_slice())),
        Direction::Write => ((memory, colors.as_slice()), (section, image.palette)),
    };
    let width = layout.width();
    let input = src.layout.span(0, 0, width).ok_or(state("行の長さ"))?;
    let output = dst.layout.span(0, 0, width).ok_or(state("行の長さ"))?;
    let (from, to) = (src.layout.depth(), dst.layout.depth());
    let same = from == to && source == target;
    for j in 0..count {
        let from_at = src.address(j)?;
        let bytes = match host {
            Some(rows) => {
                let first = host_len(from_at);
                rows.get(first..first.saturating_add(host_len(input.len))).ok_or(state("装置のビットマップの行"))?.to_vec()
            }
            None => abi::read_vec(process, env, Va::new(from_at), host_len(input.len)).or_unsupported(api, Gdi32Case::UnreadablePixelMemory)?,
        };
        let address = dst.address(j)?;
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
                let raw = input.get(&bytes, x, 0).ok_or(state("画素の位置"))?;
                let value = if same {
                    raw
                } else {
                    let rgb = from_raw(raw, from, source).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
                    let mapped = if to == Depth::Indexed1 { rgb.nearest(target) } else { to_raw(rgb, to, target) };
                    mapped.ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?
                };
                output.put(&mut row, x, 0, value).ok_or(state("画素の位置"))?;
            }
            row
        };
        abi::write_bytes(process, env, Va::new(address), &result).or_unsupported(api, Gdi32Case::UnwritablePixelMemory)?;
    }
    Ok(Reply::Return(if direction == Direction::Read { count.max(1) } else { rows }))
}

#[cfg(test)]
mod tests {
    use super::{Depth, Direction, Layout, Plane, row_offset, transfer_rows};

    // 画像の各行の下からの番号を、メモリに現れる順で列挙する。
    fn memory_rows(height: u32, top_down: bool) -> Vec<u32> {
        let mut rows: Vec<_> = (0..height).collect();
        if top_down {
            rows.reverse();
        }
        rows
    }

    fn expected(rows: &[u32], line: u32, layout: Layout) -> u32 {
        let index = rows.iter().position(|&n| n == line).unwrap();
        let stride = 7u32.saturating_mul(u32::from(layout.depth().bits())).div_ceil(32).saturating_mul(4);
        u32::try_from(index).unwrap().saturating_mul(stride)
    }

    #[test]
    fn all_scanline_orders_and_offsets() {
        let depths = [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32];
        for h in 1i32..=4 {
            let height = h.unsigned_abs();
            let layouts: Vec<_> = depths.iter().flat_map(|&depth| [h, -h].map(|signed| Layout::new(7, signed, depth).unwrap())).collect();
            for start in 0..=height {
                for lines in 0..=height.saturating_add(1) {
                    let wanted = (start..height).take(usize::try_from(lines).unwrap()).collect::<Vec<_>>();
                    for &section in &layouts {
                        let original = memory_rows(height, section.top_down());
                        let image = Plane { bits: 0, rows: height, start, layout: section };
                        for (buffer, dir) in layouts.iter().flat_map(|&b| [(b, Direction::Read), (b, Direction::Write)]) {
                            let (count, rows) = transfer_rows(dir, buffer, height, start, lines);
                            assert_eq!(usize::try_from(count).unwrap(), wanted.len());
                            let packed = memory_rows(if dir == Direction::Write { lines } else { count }, buffer.top_down());
                            let memory = Plane { bits: 0, rows, start: 0, layout: buffer };
                            for (j, &scan) in (0u32..).zip(&wanted) {
                                assert_eq!(image.address(j).unwrap(), expected(&original, scan, section));
                                assert_eq!(memory.address(j).unwrap(), expected(&packed, j, buffer));
                            }
                            assert_eq!(row_offset(buffer, rows, rows), None);
                        }
                    }
                }
            }
        }
    }
}
