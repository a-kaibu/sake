//! zlib の流れ (RFC 1950・1951)。Windows の圧縮と同じバイトを出す: 一致の探し方は [`super::matching`]、塊の符号は
//! [`super::huffman`]。塊は 32767 個の記号ごとに切る。

use super::huffman::{self, Bits};
use super::matching::{self, Token};

/// 一つの塊に入れる記号の数 (memLevel 9)。
const SYMBOLS: usize = 32767;

/// 絵の種類ごとの圧縮の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Effort {
    /// フィルターを掛ける絵 (8 ビット以上の灰色と色)。
    Filtered,
    /// 8 ビットのパレット。
    Palette,
    /// 8 ビット未満の灰色とパレット。
    Packed,
}

/// `data` を収める窓のビット数 (libpng の縮め方)。
const fn window_bits(data: usize) -> u32 {
    let mut bits = 15_u32;
    while bits > 9 && data <= 16384 && data.saturating_add(262) <= (1_usize << bits.saturating_sub(1)) {
        bits = bits.saturating_sub(1);
    }
    bits
}

/// 無圧縮の塊にできる元のバイト。zlib は窓 (`window` の 2 倍) を `window` ずつ捨て、塊の始まりが捨てた所にあれば無圧縮にしない。
fn held(data: &[u8], (start, end): (usize, usize), window: usize) -> Option<&[u8]> {
    let reach = window.saturating_sub(262);
    let dropped = end.saturating_sub(reach).checked_div(window)?.saturating_mul(window);
    data.get(start..end).filter(|_| start >= dropped)
}

/// `data` を圧縮した zlib の流れ。
pub(super) fn zlib(data: &[u8], effort: Effort) -> Option<Vec<u8>> {
    let window = window_bits(data.len());
    let method = 8 | (window.saturating_sub(8) << 4);
    // FLEVEL は圧縮の段で、段 4 は 1、段 7 は 3。
    let level: u32 = match effort {
        Effort::Filtered | Effort::Palette => 1,
        Effort::Packed => 3,
    };
    let flags = level << 6;
    let check = 31_u32.saturating_sub((method.wrapping_shl(8) | flags) % 31);
    let [first, ..] = method.to_le_bytes();
    let [second, ..] = flags.saturating_add(check % 31).to_le_bytes();
    let mut bits = Bits::after(vec![first, second]);
    let size = 1_usize << window;
    let (tokens, tail) = matching::tokens(data, effort, size.saturating_sub(262))?;
    let mut start = 0_usize;
    let mut blocks = tokens.chunks(SYMBOLS).peekable();
    let mut last = Vec::new();
    while let Some(block) = blocks.next() {
        if block.len() < SYMBOLS && blocks.peek().is_none() {
            last.extend_from_slice(block);
            break;
        }
        let end = start.saturating_add(matching::spanned(block));
        huffman::block(&mut bits, block, held(data, (start, end), size), huffman::Place::Middle)?;
        start = end;
    }
    last.extend(tail.map(Token::Literal));
    huffman::block(&mut bits, &last, held(data, (start, data.len()), size), huffman::Place::Last)?;
    let mut out = bits.finish();
    out.extend(zlib_rs::adler32::adler32(1, data).to_be_bytes());
    Some(out)
}
