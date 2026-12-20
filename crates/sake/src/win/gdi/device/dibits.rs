//! DIB セクションとゲストのバッファの間で走査線を写す。
//! 走査線の番号は下から、メモリの行は高さの符号に従う。部分転送のバッファは写す行だけを詰める。

use sake_cpu::integer::{low_u16, low_u32, u64_from_usize};
use super::{BI_BITFIELDS, DEFAULT_ENTRIES, DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest, write_guest};
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::unsupported;
use crate::win::gdi::Dib;
use crate::win::gdi::api::BI_RGB;
use crate::win::gdi::surface::{Depth, Layout, Quad, from_raw, to_raw};
use crate::win::{Env, Reply, Windows, state};

/// 転送の向き。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    /// GetDIBits。
    Read,
    /// SetDIBits。
    Write,
}

/// # 契約
/// - 前: なし
/// - 後: 実際に写す行数とバッファ内の行数。上から下の SetDIBits は、指定行数が残りの高さを超えてもバッファの最後の行から数える @test(all_scanline_orders_and_offsets)
fn transfer_rows(direction: Direction, buffer: Layout, height: u32, start: u32, lines: u32) -> (u32, u32) {
    let count = lines.min(height.saturating_sub(start));
    let rows = if direction == Direction::Write && buffer.top_down() { lines } else { count };
    (count, rows)
}

/// 走査線 j のバイト位置。行の末尾の余白は位置の計算にだけ含める。
///
/// # 契約
/// - 前: なし
/// - 拒む: 行の範囲外か、位置が収まらなければ None
/// - 後: 上向きの並びなら j 行目、上から下の並びなら rows-1-j 行目の先頭 @test(all_scanline_orders_and_offsets)
fn row_offset(layout: Layout, rows: u32, j: u32) -> Option<u32> {
    let reversed = rows.checked_sub(j.checked_add(1)?)?;
    let index = if layout.top_down() { reversed } else { j };
    index.checked_mul(layout.stride())
}

/// GetDIBits の色表。元が同じビット数なら元の表、異なる場合は Windows の標準色
/// (kikizake pixel-32)。8 ビットの中央 236 色は赤 3、緑 3、青 2 ビットの格子。
///
/// # 契約
/// - 前: なし
/// - 後: 色数 2・16・256 のときの既定の色表、その他は空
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

/// 16 ビットの BI_BITFIELDS の色マスク (赤・緑・青の順)。
const MASK555: [u32; 3] = [0x7c00, 0x03e0, 0x001f];
const MASK565: [u32; 3] = [0xf800, 0x07e0, 0x001f];

/// # 契約
/// - 前: なし
/// - 後: 色マスクを見出しに続く 3 DWORD にする
fn masks(depth: Depth) -> Vec<u8> {
    let words = if depth == Depth::Rgb565 { MASK565 } else { MASK555 };
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

/// GetDIBits の画素取得時には画像全体のバイト数を返し、色数の二欄を 0 にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 見出しの末尾と色表を書けないときは End
/// - 後: 解像度の二欄は保ち、BI_BITFIELDS ならマスク、色表形式ならパレットも返す
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_info(win: &Windows, env: &mut Env<'_>, info: u32, header: &[u8], layout: Layout, palette: &[Quad], usage: u32) -> Result<(), End> {
    let fields = [layout.bytes(), header_word(header, 24), header_word(header, 28), 0, 0];
    let mut data: Vec<u8> = fields.into_iter().flat_map(u32::to_le_bytes).collect();
    if header_word(header, 16) == BI_BITFIELDS {
        data.extend(masks(layout.depth()));
    } else if usage != DIB_RGB_COLORS && layout.depth().bits() <= 8 {
        // 実機: 番号の形式の GetDIBits は色表に恒等の番号 (項目 i に番号 i) を u16 で書く —
        // 色をパレットの項目に対応させない (membad プローブの getpal — 色表の色をパレットの
        // 別の項目の色に逆転させても 0・1・2・3 と並ぶ)。
        for i in 0..palette.len() {
            data.extend(low_u16(low_u32(u64_from_usize(i))).to_le_bytes());
        }
    } else {
        data.extend(palette.iter().flat_map(|q| q.bytes()));
    }
    let addr = info.checked_add(20).ok_or(unsupported("GetDIBits", "書けない BITMAPINFO"))?;
    if !write_guest(win, env, addr, &data)? {
        return Err(unsupported("GetDIBits", "書けない BITMAPINFO"));
    }
    Ok(())
}

/// BITMAPINFO の解釈の入力 — 方向と見出しの番地・色表の使い方・DC。
struct BufferInput {
    direction: Direction,
    info: u32,
    usage: u32,
    dc: u32,
}

/// BITMAPINFOHEADER と後続のマスク・色表を解釈する。GetDIBits はマスクと色表を返す側。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない見出し、幅の不一致、無効な高さ・形式・色表は End
/// - 後: バッファの行の並びと色表。16 ビットの BI_BITFIELDS で読むときは元の 565 を保ち、他は 555
/// - 変える: env
/// - 失敗: 変えうる env — メモリを借りる。見出しを書く途中で止まる
fn buffer(win: &Windows, env: &mut Env<'_>, at: crate::win::api::At, api: &'static str, dib: &Dib, input: BufferInput) -> Result<Result<(Layout, Vec<Quad>), Reply>, End> {
    let BufferInput { direction, info, usage, dc } = input;
    // 実機は読めない BITMAPINFO を access violation とする (membad プローブの setdib.info_null/info_wild/info_edge)。
    let header = match crate::win::api::read_vec(win, env, at, info, HEADER_LEN)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    // 実機: BITMAPINFOHEADER (40) の他に V4 (108)・V5 (124) の見出しも読む (membad プローブの setdib.v4/v5)。
    // 先の 40 バイトは同じ並びで、マスクと色表は見出しの大きさの分だけ後ろへずれる。
    // BITMAPCOREHEADER (12) も読む (membad プローブの setdib.core) — 幅と高さは 16 ビットで圧縮は無く、高さは符号なし。
    // 実機: 大きさは 12 (core) か 40 以上なら読む — 41・44・100・110 も成功し 13-39 は無音の失敗
    // (membad プローブの setdib.size*)。失敗は last error を変えずに 0 を返す。
    let header_len = header_word(&header, 0);
    if header_len != 12 && !(40..=248).contains(&header_len) {
        return Ok(Err(Reply::Return(0)));
    }
    let (width, height, format, compression) = if header_len == 12 {
        let width = header_word(&header, 4) & 0xffff;
        let height = header_word(&header, 6) & 0xffff;
        let planes = header_word(&header, 8) & 0xffff;
        let bits = header_word(&header, 10) & 0xffff;
        (width, height, planes | bits << 16, BI_RGB)
    } else {
        (header_word(&header, 4), header_word(&header, 8), header_word(&header, 12), header_word(&header, 16))
    };
    let height = height.cast_signed();
    let bad_format = unsupported(api, "幅かビット数か圧縮が違う形");
    if width != dib.layout.width() || format & 0xffff != 1 {
        return Err(bad_format);
    }
    if height == 0 {
        return Err(unsupported(api, "高さが 0 の形"));
    }
    let table = info.wrapping_add(header_len);
    let depth = match (compression, u16::try_from(format >> 16).map_err(|_| unsupported(api, "幅かビット数か圧縮が違う形"))?) {
        (BI_RGB, bits) => Depth::from_bits(bits),
        (BI_BITFIELDS, 16) if direction == Direction::Read => {
            Some(if dib.layout.depth() == Depth::Rgb565 { Depth::Rgb565 } else { Depth::Rgb555 })
        }
        (BI_BITFIELDS, 16) => {
            let bytes = match crate::win::api::read_vec(win, env, at, table, 12)? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(Err(reply)),
            };
            // 実機: どんなマスクでも受理する (bfsec — 野性のマスクでも成功)。5-5-5 は正確に、他は 5-6-5 の並びで近似する。
            if bytes == masks(Depth::Rgb555) { Some(Depth::Rgb555) } else { Some(Depth::Rgb565) }
        }
        _ => None,
    };
    // 実機: BI_RGB で 1・4・8・16・24・32 以外のビット数は無音で 0 (membad プローブの setdibbit.bit2 — last error は変わらない)。
    if depth.is_none() && compression == BI_RGB {
        return Ok(Err(Reply::Return(0)));
    }
    let layout = depth.and_then(|d| Layout::new(width.cast_signed(), height, d)).ok_or(bad_format)?;
    let depth = layout.depth();
    let (from, to) = match direction {
        Direction::Read => (dib.layout.depth(), depth),
        Direction::Write => (depth, dib.layout.depth()),
    };
    if from.bits() > 8 && to == Depth::Indexed8 {
        return Err(unsupported(api, "真の色から 8 ビット色表への変換"));
    }
    let palette = if depth.bits() <= 8 {
        let cap = 1u32 << depth.bits();
        let used = header_word(&header, 32);
        let count = if used == 0 { cap } else { used };
        if direction == Direction::Write && usage != DIB_RGB_COLORS {
            // 実機: 番号の形式では u16 の番号の並びを、DC に選んであるパレットの大きさで割った
            // 剰余の項目に引く (membad プローブの sdipal — StretchDIBits と同じ規則)。
            let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(2)))? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(Err(reply)),
            };
            match crate::win::gdi::palette::translate_indices(win, dc, &bytes) {
                Some(colors) => colors,
                None => {
                    let reply = win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0)?;
                    return Ok(Err(reply));
                }
            }
        } else if direction == Direction::Write {
            let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(4)))? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(Err(reply)),
            };
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        } else {
            let mut colors = if depth == dib.layout.depth() { dib.palette.clone() } else { default_table(host_len(cap)) };
            colors.truncate(host_len(count));
            colors
        }
    } else {
        Vec::new()
    };
    if direction == Direction::Read {
        write_info(win, env, info, &header, layout, &palette, usage)?;
    }
    Ok(Ok((layout, palette)))
}

/// DIB の走査線の片側。
struct Plane<'a> {
    /// 画素の先頭。
    bits: u32,
    /// 行の幅、形式と向き。
    layout: Layout,
    /// 色表。
    palette: &'a [Quad],
    /// メモリに並ぶ行数。
    rows: u32,
    /// 最初に写す走査線の番号。
    start: u32,
}

impl Plane<'_> {
    /// # 契約
    /// - 前: なし
    /// - 拒む: 番地が収まらないときは End
    /// - 後: 転送中の j 行目の番地
    fn address(&self, j: u32) -> Result<u32, End> {
        self.start.checked_add(j).and_then(|line| row_offset(self.layout, self.rows, line))
            .and_then(|offset| self.bits.checked_add(offset)).ok_or(state("画素の場所"))
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: DIB_PAL_COLORS、無効な形式、読めないか書けないメモリ、色表にない番号、真の色から 8 ビットへの変換は End
/// - 後: 両側の形式と行の向きに従って画素を写す。Get は 0 行でも 1、上から下の Set は指定行数を返す。行末の余白と最後のバイトの未使用ビットは保つ
/// - 変える: env
/// - 失敗: 変えうる env — 色表と画素を書く途中で止まる
/// - 順序: GetDIBits は見出しに続く色表またはマスクを書いてから画素を写す
pub(super) fn copy(win: &Windows, env: &mut Env<'_>, at: crate::win::api::At, dib: &Dib, direction: Direction, [start, lines, bits, info, usage]: [u32; 5], dc: u32) -> Result<Reply, End> {
    let api = match direction { Direction::Read => "GetDIBits", Direction::Write => "SetDIBits" };
    let (layout, colors) = match buffer(win, env, at, api, dib, BufferInput { direction, info, usage, dc })? {
        Ok(pair) => pair,
        Err(reply) => return Ok(reply),
    };

    let (count, rows) = transfer_rows(direction, layout, dib.layout.height(), start, lines);
    let section = Plane { bits: dib.bits.get(), layout: dib.layout, palette: &dib.palette, rows: dib.layout.height(), start };
    let memory = Plane { bits, layout, palette: &colors, rows, start: 0 };
    let (src, dst) = match direction {
        Direction::Read => (section, memory),
        Direction::Write => (memory, section),
    };
    let (from, to) = (src.layout.depth(), dst.layout.depth());
    let width = layout.width();
    let input = src.layout.span(0, 0, width).ok_or(state("行の長さ"))?;
    let output = dst.layout.span(0, 0, width).ok_or(state("行の長さ"))?;
    let same = from == to && src.palette == dst.palette;
    for j in 0..count {
        let bytes = read_guest(win, env, src.address(j)?, host_len(input.len))?.ok_or(unsupported(api, "読めない画素のメモリ"))?;
        let address = dst.address(j)?;
        let result = if same && !to.packed() {
            bytes
        } else {
            let mut row = if to.packed() {
                read_guest(win, env, address, host_len(output.len))?.ok_or(unsupported(api, "読めない画素のメモリ"))?
            } else {
                vec![0; host_len(output.len)]
            };
            for x in 0..width {
                let raw = input.get(&bytes, x, 0).ok_or(state("画素の位置"))?;
                let value = if same {
                    raw
                } else {
                    let rgb = from_raw(raw, from, src.palette);
                    let mapped = if to == Depth::Indexed1 { rgb.nearest(dst.palette) } else { to_raw(rgb, to, dst.palette) };
                    mapped.ok_or(state("色表が空の DIB"))?
                };
                output.put(&mut row, x, 0, value).ok_or(state("画素の位置"))?;
            }
            row
        };
        if !write_guest(win, env, address, &result)? {
            return Err(unsupported(api, "書けない画素のメモリ"));
        }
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
                        let image = Plane { bits: 0, rows: height, start, layout: section, palette: &[] };
                        for (buffer, dir) in layouts.iter().flat_map(|&b| [(b, Direction::Read), (b, Direction::Write)]) {
                            let (count, rows) = transfer_rows(dir, buffer, height, start, lines);
                            assert_eq!(usize::try_from(count).unwrap(), wanted.len());
                            let packed = memory_rows(if dir == Direction::Write { lines } else { count }, buffer.top_down());
                            let memory = Plane { bits: 0, rows, start: 0, layout: buffer, palette: &[] };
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
