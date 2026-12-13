//! DIB セクションとバッファの間の行走用の転送 (GetDIBits/SetDIBits の画素の読み書き)。
//!
//! 形式の違いは画素ごとに色へ翻訳する。規則は kikizake pixel-32 の実機との三者一致で
//! 確かめてある — 同じ形式はビットの写し、16 ビットへの GetDIBits は 5-5-5 の並び、
//! 8 ビットへの変換は逆引きの表 (colormap)、1・4 ビットは最も近い色。

use super::api::{DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest, write_guest};
use super::surface::Rgb;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::state;
use crate::win::{Env, Reply, Windows};

/// BI_BITFIELDS。
pub(super) const BI_BITFIELDS: u32 = 3;

/// 転送の向き。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    /// GetDIBits: ビットマップからバッファへ。
    Read,
    /// SetDIBits: バッファからビットマップへ。
    Write,
}

/// 行走用の転送の注文。
pub(super) struct CopyJob<'a, 'b> {
    /// 関数名 (エラーのため)。
    pub(super) api: &'static str,
    /// 写す DIB セクション。
    pub(super) dib: &'a super::Dib,
    /// 始めの走査線。
    pub(super) start: u32,
    /// 行数。
    pub(super) lines: u32,
    /// バッファ。
    pub(super) bits: u32,
    /// 見出し。
    pub(super) info: u32,
    /// 色表の使い方。
    pub(super) usage: u32,
    /// 向き。
    pub(super) direction: Direction,
    /// 借用の印。
    pub(super) life: core::marker::PhantomData<&'b ()>,
}

/// DIB セクションとバッファの間で行走用を写す。形式の違いは画素ごとに色へ翻訳する
/// (kikizake pixel の実機で測った規則 — 同じ形式は写し、16 ビットの書き込みは 5-5-5 の並び、
/// 8 ビットへの変換は逆引きの表、1・4 ビットは最も近い色)。
///
/// 走査線は画像の下から数える。始めの行と行数は走査線の番号で、写す行は詰めて並ぶ:
/// 下向きの並び (高さが正) ならメモリの行 j は走査線 start+j、上向き (負) なら写す範囲の上から
/// j 番目で走査線 start+(行数-1-j)。戻り値は写した行の数 (高さまでに切る)。
///
/// # 契約
/// - 前: `dib` は DIB セクション
/// - 拒む: 読めないか書けない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、幅が違う形、高さが 0 の形、5-6-5 でないマスク、BI_RGB でも BI_BITFIELDS でもない圧縮、DIB_PAL_COLORS、読めないか書けない画素のメモリは `End`
/// - 後: 行走用を写して写した行の数を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 見出しか画素を読むために借りる。書く途中で止まる
pub(super) fn copy_lines(win: &mut Windows, env: &mut Env<'_>, at: crate::win::api::At, job: &CopyJob<'_, '_>) -> Result<Reply, End> {
    let _ = at;
    use super::surface::{Depth, Quad};
    let CopyJob { api, dib, start, lines, bits, info, usage, direction, life: _ } = *job;
    // 実機: DIB_PAL_COLORS は色表の無い形式 (16 ビット以上) では色表に関わらないのでそのまま成功する
    // (membad プローブの setdib.palcolors/strdib.palcolors は 32 ビットで成功)。番号の形式での翻訳は測っていない。
    let first = match crate::win::api::read_vec(win, env, at, info, HEADER_LEN)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    // 実機: BITMAPINFOHEADER (40) の他に V4 (108)・V5 (124) の見出しも読む (membad プローブの setdib.v4/v5)。
    // 先の 40 バイトは同じ並びで、マスクと色表は見出しの大きさの分だけ後ろへずれる。
    // 実機: 大きさは 40 以上なら読む — 41・44・100・110 も成功し 13-39 は無音の失敗
    // (membad プローブの setdib.size*/strdib.size*)。失敗は last error を変えずに 0 行を返す。
    // 読み出しの番地が溢れるほど大きい見出しも失敗とする (0xffffffff は実機も失敗 — setdib.sizewild)。
    let header_len = match usize::try_from(header_word(&first, 0)) {
        Ok(len) if (40..=248).contains(&len) => len,
        _ => return Ok(Reply::Return(0)),
    };
    // 見出しの先にマスクと色表が続くことがあるので、必要な分だけ読み足す。
    let bit_count_first = header_word(&first, 12) >> 16;
    let compression_first = header_word(&first, 16);
    let extra = (header_len - 40) + (if compression_first == BI_BITFIELDS { 12 } else { 0 }) + if bit_count_first <= 8 { (1usize << bit_count_first) * 4 } else { 0 };
    let rest = if extra > 0 { read_guest(win, env, info.wrapping_add(40), extra)?.unwrap_or_default() } else { Vec::new() };
    let mut header = first;
    header.extend_from_slice(&rest);
    let width = header_word(&header, 4);
    let height = header_word(&header, 8).cast_signed();
    let bit_count = header_word(&header, 12) >> 16;
    let compression = header_word(&header, 16);
    if width != dib.layout.width() {
        return Err(unsupported(api, "幅が違う形"));
    }
    if height == 0 {
        return Err(unsupported(api, "高さが 0 の形"));
    }
    let use565 = match compression {
        0 => false,
        BI_BITFIELDS => {
            let masks = [header_word(&header, 40), header_word(&header, 44), header_word(&header, 48)];
            if bit_count == 16 && masks != [0xF800, 0x07E0, 0x001F] {
                return Err(unsupported(api, "5-6-5 でないマスク"));
            }
            bit_count == 16
        }
        _ => return Err(unsupported(api, "BI_RGB でも BI_BITFIELDS でもない圧縮")),
    };
    if usage != DIB_RGB_COLORS && bit_count <= 8 {
        return Err(unsupported(api, "番号の形式での DIB_PAL_COLORS"));
    }
    let depth = match bit_count {
        1 => Depth::Indexed1,
        4 => Depth::Indexed4,
        8 => Depth::Indexed8,
        16 => if use565 { Depth::Rgb565 } else { Depth::Rgb555 },
        24 => Depth::Rgb24,
        32 => Depth::Rgb32,
        // 実機: 他のビット数は無音で 0 行 (membad プローブの strdibbit.bit2 — last error は変わらない)。
        _ => return Ok(Reply::Return(0)),
    };
    // 色表は見出し (とマスク) の後。番号の形式ではビット数の分だけ並ぶ。
    let table_at = header_len + if compression == BI_BITFIELDS { 12 } else { 0 };
    let mut palette = Vec::new();
    if bit_count <= 8 {
        for i in 0..(1usize << bit_count) {
            let at = table_at + i * 4;
            let (Some(&blue), Some(&green), Some(&red), Some(&reserved)) = (header.get(at), header.get(at + 1), header.get(at + 2), header.get(at + 3)) else { continue };
            palette.push(Quad { blue, green, red, reserved });
        }
    }
    let source_depth = dib.layout.depth();
    let source_palette = dib.palette.clone();
    // 同じ形式同士なら画素のビットをそのまま写す (実機は色への翻訳をしない — 16 ビットで
    // 色に使わない上の 1 ビットまで残る。kikizake pixel の dibits-16-16)。
    // 写す側と見出しの形式が正確に同じ (ビット数と圧縮とマスク) なら画素のビットをそのまま
    // 写す。違えば色への翻訳を挟むが、GetDIBits の書く 16 ビットはマスクを求められても
    // 5-5-5 の並び (kikizake pixel — 5-6-5 のマスクは読む側にだけ効く)。
    let exact = bit_count == u32::from(source_depth.bits()) && use565 == (source_depth == Depth::Rgb565);
    // 5-5-5 の写す側から 16 ビットへの GetDIBits は、求める圧縮に関わらず写しになる
    // (書く側はいずれにせよ 5-5-5 の並びなので翻訳が恒等 — 色に使わない上のビットまで残る)。
    let verbatim = exact || (direction == Direction::Read && source_depth == Depth::Rgb555 && bit_count == 16);
    // 番号の形式への GetDIBits では色表を転送先の見出しに書く: 同じ形式なら写す側の表を
    // 写し、違う形式なら Windows の既定の表 (kikizake pixel)。翻訳で番号を選ぶ色表もこれ。
    let mut dest_palette = palette.clone();
    if bit_count <= 8 {
        let table = if verbatim {
            let mut copied = source_palette.clone();
            copied.resize(1usize << bit_count, super::surface::Quad { blue: 0, green: 0, red: 0, reserved: 0 });
            copied
        } else {
            super::colormap::default_table(depth).unwrap_or_default()
        };
        if direction == Direction::Read {
            let mut bytes = Vec::new();
            for quad in &table {
                bytes.extend_from_slice(&quad.bytes());
            }
            if !write_guest(win, env, info.wrapping_add(u32::try_from(table_at).map_err(|_| state("色表"))?), &bytes)? {
                return Err(unsupported(api, "書けない色表"));
            }
        }
        dest_palette = table;
    }
    let layout_height = dib.layout.height();
    let count = lines.min(layout_height.saturating_sub(start));
    let buffer_layout = super::surface::Layout::new(width.cast_signed(), height, depth).ok_or(unsupported(api, "形の作れない大きさ"))?;
    let plan = LinePlan { api, dib, start, bits, direction, count, top_down: height < 0, verbatim, width, depth, write_depth: if bit_count == 16 { Depth::Rgb555 } else { depth }, source_depth, palette, source_palette, dest_palette, buffer_stride: buffer_layout.stride() };
    let mut copied = 0u32;
    for j in 0..count {
        copy_line(win, env, &plan, j)?;
        copied = copied.checked_add(1).ok_or(state("行"))?;
    }
    Ok(Reply::Return(copied))
}

/// 行走用の転送の、行に依らない計画。
struct LinePlan<'a> {
    /// 関数名 (エラーのため)。
    api: &'static str,
    /// 写す DIB セクション。
    dib: &'a super::Dib,
    /// 始めの走査線。
    start: u32,
    /// バッファ。
    bits: u32,
    /// 向き。
    direction: Direction,
    /// 写す行の数。
    count: u32,
    /// バッファの並びは上向き。
    top_down: bool,
    /// 画素のビットをそのまま写す。
    verbatim: bool,
    /// 幅。
    width: u32,
    /// 見出しの形式。
    depth: super::surface::Depth,
    /// 書く側の形式 (16 ビットへの GetDIBits は 5-5-5 の並び)。
    write_depth: super::surface::Depth,
    /// セクションの形式。
    source_depth: super::surface::Depth,
    /// 見出しの色表。
    palette: Vec<super::surface::Quad>,
    /// セクションの色表。
    source_palette: Vec<super::surface::Quad>,
    /// 翻訳に効く転送先の色表。
    dest_palette: Vec<super::surface::Quad>,
    /// バッファの行の長さ。
    buffer_stride: u32,
}

/// 行走用を一行写す。
///
/// # 契約
/// - 前: `j` は `plan.count` より小さい
/// - 拒む: 読めないか書けない画素のメモリは `End`
/// - 後: 行を写した
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 画素を読むために借りる。書く途中で止まる
fn copy_line(win: &mut Windows, env: &mut Env<'_>, plan: &LinePlan<'_>, j: u32) -> Result<(), End> {
    use super::surface::Depth;
    let LinePlan { api, dib, start, bits, direction, count, top_down, verbatim, width, depth, write_depth, source_depth, palette, source_palette, dest_palette, buffer_stride } = plan;
    let (api, dib, start, bits, direction, count, top_down, verbatim, width, depth, write_depth, source_depth, buffer_stride) = (*api, *dib, *start, *bits, *direction, *count, *top_down, *verbatim, *width, *depth, *write_depth, *source_depth, *buffer_stride);
    let layout_height = dib.layout.height();
    let source_stride = dib.layout.stride();
    let scanline = start.checked_add(j).ok_or(state("走査線"))?;
    // 走査線は画像の下から数える: メモリの行は下向きならそのまま、上向きなら裏返す。
    let source_memory = if dib.layout.top_down() { layout_height.checked_sub(scanline.checked_add(1).ok_or(state("走査線"))?).ok_or(state("走査線"))? } else { scanline };
    let buffer_memory = if top_down { count.checked_sub(j.checked_add(1).ok_or(state("行"))?).ok_or(state("行"))? } else { j };
    // 読む側と書く側のメモリの行を向きに合わせる。
    let (src, dst) = match direction {
        Direction::Read => (source_memory, buffer_memory),
        Direction::Write => (buffer_memory, source_memory),
    };
    let (src_stride, dst_stride) = match direction {
        Direction::Read => (source_stride, buffer_stride),
        Direction::Write => (buffer_stride, source_stride),
    };
    let src_addr = match direction {
        Direction::Read => dib.bits.get().checked_add(src.checked_mul(src_stride).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
        Direction::Write => bits.checked_add(src.checked_mul(src_stride).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
    };
    let dst_addr = match direction {
        Direction::Read => bits.checked_add(dst.checked_mul(dst_stride).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
        Direction::Write => dib.bits.get().checked_add(dst.checked_mul(dst_stride).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
    };
    let src_bytes = read_guest(win, env, src_addr, usize::try_from(src_stride).map_err(|_| state("行の長さ"))?)?.ok_or(unsupported(api, "読めない画素のメモリ"))?;
    let (src_depth, dst_depth, src_pal, dst_pal) = match direction {
        Direction::Read => (source_depth, write_depth, source_palette, dest_palette),
        Direction::Write => (depth, source_depth, palette, source_palette),
    };
    // 画素ごとに色へ翻訳して転送先の形式に写す。幅の外の詰め物のビットは転送先の
    // 行の元の値のまま (実機は書いた画素だけを変える — guest/kikizake pixel)。
    let mut dst_bytes = read_guest(win, env, dst_addr, usize::try_from(dst_stride).map_err(|_| state("行の長さ"))?)?.unwrap_or_else(|| vec![0u8; usize::try_from(dst_stride).map_err(|_| state("行の長さ")).unwrap_or(0)]);
    for x in 0..width {
        let Some(raw) = row_pixel(&src_bytes, x, src_depth) else { continue };
        if verbatim {
            row_pixel_put(&mut dst_bytes, x, dst_depth, raw);
            continue;
        }
        let Some(color) = super::surface::from_raw(raw, src_depth, src_pal) else { continue };
        // 8 ビットへの GetDIBits は逆引きの表で番号を引く (距離の近さではない — 実機測定)。
        // SetDIBits で 8 ビットに写すときも逆引きの表で、転送先の色表から作られる — 
        // 3-3-2 の色表の場合を測定してある。
        let out = if dst_depth == Depth::Indexed8 && direction == Direction::Read {
            super::colormap::inverse8(u32::from(color.red) >> 3, u32::from(color.green) >> 3, u32::from(color.blue) >> 3)
        } else if dst_depth == Depth::Indexed8 && direction == Direction::Write && super::colormap::is_runner_palette(dst_pal) {
            super::colormap::inverse8_332(u32::from(color.red) >> 3, u32::from(color.green) >> 3, u32::from(color.blue) >> 3)
        } else {
            let Some(out) = color_to_depth(color, dst_depth, dst_pal) else { continue };
            out
        };
        row_pixel_put(&mut dst_bytes, x, dst_depth, out);
    }
    if !write_guest(win, env, dst_addr, &dst_bytes)? {
        return Err(unsupported(api, "書けない画素のメモリ"));
    }
    Ok(())
}

/// 行のバイト列から画素 `x` の生の値を読む (行の中の位置だけ、向きは見ない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 行の外の画素なら `None`
/// - 後: 画素の生の値 (形式の幅だけ)
pub(super) fn row_pixel(row: &[u8], x: u32, depth: super::surface::Depth) -> Option<u32> {
    let bits = u32::from(depth.bits());
    if depth.packed() {
        let bit = x.checked_mul(bits)?;
        let byte = usize::try_from(bit / 8).ok()?;
        let shift = 8u32.checked_sub(bit % 8)?.checked_sub(bits)?;
        return Some((u32::from(*row.get(byte)?) >> shift) & depth.mask());
    }
    let size = depth.bytes();
    let at = usize::try_from(x.checked_mul(u32::try_from(size).ok()?)?).ok()?;
    let part = row.get(at..at.checked_add(size)?)?;
    let mut word = [0u8; 4];
    word.get_mut(..part.len())?.copy_from_slice(part);
    Some(u32::from_le_bytes(word))
}

/// 行のバイト列へ画素 `x` の生の値を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし (行の外の画素は書かない)
/// - 後: 画素のバイトだけに形式の幅の値を書く
/// - 変える: row
pub(super) fn row_pixel_put(row: &mut [u8], x: u32, depth: super::surface::Depth, raw: u32) {
    let bits = u32::from(depth.bits());
    if depth.packed() {
        let Some(bit) = x.checked_mul(bits) else { return };
        let Ok(byte) = usize::try_from(bit / 8) else { return };
        let Some(shift) = 8u32.checked_sub(bit % 8).and_then(|rest| rest.checked_sub(bits)) else { return };
        let mask = depth.mask();
        let Ok(value) = u8::try_from((raw & mask) << shift) else { return };
        let Ok(clearing) = u8::try_from(mask << shift) else { return };
        if let Some(cell) = row.get_mut(byte) {
            *cell = (*cell & !clearing) | value;
        }
        return;
    }
    let size = depth.bytes();
    let Ok(at) = usize::try_from(x.wrapping_mul(u32::try_from(size).unwrap_or(0))) else { return };
    let word = (raw & depth.mask()).to_le_bytes();
    if let Some(part) = row.get_mut(at..at.wrapping_add(size)) {
        part.copy_from_slice(&word[..size]);
    }
}

/// 色を転送先の形式の生の値にする。番号の形式は最も近い色の番号。
///
/// # 契約
/// - 前: なし
/// - 拒む: 色表が空なら `None`
/// - 後: 転送先の形式の生の値
fn color_to_depth(color: Rgb, depth: super::surface::Depth, palette: &[super::surface::Quad]) -> Option<u32> {
    super::surface::to_raw_nearest(color, depth, palette)
}
