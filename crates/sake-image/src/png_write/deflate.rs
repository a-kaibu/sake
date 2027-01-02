//! zlib の流れ (RFC 1950・1951)。Windows の圧縮と同じバイトを出す: 一致の探し方は [`super::matching`]、塊の符号は
//! [`super::huffman`]。塊は 32767 個の記号ごとに切る。

use sake_save::Save;

use super::huffman;
use crate::lsb::Bits;
use super::matching::{self, Matcher, Token};

/// 一つの塊に入れる記号の数 (memLevel 9)。
const SYMBOLS: usize = 32767;

/// 絵の種類ごとの圧縮の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Effort {
    /// フィルターを掛ける絵 (8 ビット以上の灰色と色)。
    Filtered,
    /// 8 ビットのパレット。
    Palette,
    /// 8 ビット未満の灰色とパレット。
    Packed,
    /// フィルターを掛けた 8 ビット未満の絵。
    PackedFiltered,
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

/// 途中まで圧縮した zlib の流れ。元のバイトは [`Deflate::feed`] で分けて渡せて、分け方で出力は変わらない。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Deflate {
    effort: Effort,
    /// 窓のビット数。元のバイトの総数で決まる。
    window: u32,
    /// 受け取った元のバイト。
    data: Vec<u8>,
    matcher: Matcher,
    /// まだ塊にしていない記号。
    tokens: Vec<Token>,
    /// 今の塊が表す元のバイトの始まり。
    start: usize,
    bits: Bits,
    /// 受け取ったバイトの Adler-32。
    check: u32,
}

impl Deflate {
    /// 総数 `length` バイトを圧縮する流れ。
    pub(super) fn new(length: usize, effort: Effort) -> Self {
        let window = window_bits(length);
        let method = 8 | (window.saturating_sub(8) << 4);
        // FLEVEL は圧縮の段で、段 4 は 1、段 7 は 3。
        let level: u32 = match effort {
            Effort::Filtered | Effort::Palette => 1,
            Effort::Packed | Effort::PackedFiltered => 3,
        };
        let flags = level << 6;
        let check = 31_u32.saturating_sub((method.wrapping_shl(8) | flags) % 31);
        let [first, ..] = method.to_le_bytes();
        let [second, ..] = flags.saturating_add(check % 31).to_le_bytes();
        let bits = Bits::after(vec![first, second]);
        Deflate { effort, window, data: Vec::new(), matcher: Matcher::new(), tokens: Vec::new(), start: 0, bits, check: 1 }
    }

    /// 元のバイトを足し、決まった塊を書く。`ended` なら流れを閉じる。
    pub(super) fn feed(&mut self, more: &[u8], ended: bool) -> Option<()> {
        self.data.extend_from_slice(more);
        self.check = zlib_rs::adler32::adler32(self.check, more);
        let size = 1_usize << self.window;
        self.matcher.run(&self.data, (self.effort, size.saturating_sub(262)), ended, &mut self.tokens)?;
        let mut taken = 0_usize;
        while let Some(block) = self.tokens.get(taken..taken.saturating_add(SYMBOLS)) {
            let end = self.start.saturating_add(matching::spanned(block));
            huffman::block(&mut self.bits, block, held(&self.data, (self.start, end), size), huffman::Place::Middle)?;
            self.start = end;
            taken = taken.saturating_add(SYMBOLS);
        }
        self.tokens.drain(..taken);
        if ended {
            self.tokens.extend(self.matcher.tail().map(Token::Literal));
            let rest = held(&self.data, (self.start, self.data.len()), size);
            huffman::block(&mut self.bits, &self.tokens, rest, huffman::Place::Last)?;
            self.bits.align();
            for byte in self.check.to_be_bytes() {
                self.bits.byte(byte);
            }
        }
        Some(())
    }

    /// 書けた圧縮後のバイト。取り出した分は消える。
    pub(super) const fn output(&mut self) -> &mut Vec<u8> {
        self.bits.output()
    }
}
