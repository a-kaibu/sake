//! 塊の符号化 (zlib の trees.c)。記号の数から符号の長さを作り、無圧縮・固定の符号・塊の符号のうち短いものを書く。

use sake_num::{Absent, Clamped, OrAbsent, len64};
use sake_save::Save;

use super::matching::Token;

#[path = "huffman_tree.rs"]
mod tree;

use tree::{codes, lengths};

/// 下の桁から詰めるビットの並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    pub(super) const fn after(out: Vec<u8>) -> Self {
        Bits { out, held: 0, count: 0 }
    }

    /// `value` の下の `count` ビットを足す。
    fn put(&mut self, value: u32, count: u32) {
        self.held |= u64::from(value) << self.count;
        self.count = self.count.saturating_add(count);
        while self.count >= 8 {
            let [low, ..] = self.held.to_le_bytes();
            self.out.push(low);
            self.held >>= 8;
            self.count = self.count.saturating_sub(8);
        }
    }

    pub(super) fn align(&mut self) {
        if self.count > 0 {
            self.put(0, 8_u32.saturating_sub(self.count));
        }
    }

    /// 区切りに揃えた後に一バイト足す。
    pub(super) fn byte(&mut self, value: u8) {
        self.put(u32::from(value), 8);
    }

    /// 詰め終えたバイト。
    pub(super) const fn output(&mut self) -> &mut Vec<u8> {
        &mut self.out
    }
}

/// 塊が流れの最後か。
#[derive(Clone, Copy)]
pub(super) enum Place {
    Middle,
    Last,
}

const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DISTANCE_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// 長さの符号の長さを書く順。
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
/// 終わりの記号。
const END: usize = 256;

/// 符号と、その後に続ける余りのビット。
#[derive(Clone, Copy)]
struct Symbol {
    code: usize,
    extra: u32,
    bits: u32,
}

/// `value` を表の符号と余りに分ける。表の一番小さい値より小さければ `None`。
fn coded(bases: &[u16], extras: &[u8], value: u16) -> Option<Symbol> {
    let code = bases.partition_point(|&base| base <= value).checked_sub(1)?;
    Some(Symbol { code, extra: u32::from(value.saturating_sub(*bases.get(code)?)), bits: u32::from(*extras.get(code)?) })
}

/// 記号の並びを、文字と長さの符号と、距離の符号の列にする。
fn symbols(tokens: &[Token]) -> Option<Vec<(Symbol, Option<Symbol>)>> {
    tokens.iter().map(|token| match *token {
        Token::Literal(byte) => Some((Symbol { code: usize::from(byte), extra: 0, bits: 0 }, None)),
        Token::Match { length, distance } => {
            let mut code = coded(&LENGTH_BASE, &LENGTH_EXTRA, length)?;
            code.code = code.code.saturating_add(END).saturating_add(1);
            Some((code, Some(coded(&DISTANCE_BASE, &DISTANCE_EXTRA, distance)?)))
        }
    }).collect()
}

/// 符号の長さの並びを、繰り返しの記号 (16・17・18) を使う列にする。
fn runs(lengths: &[u8]) -> Option<Vec<Symbol>> {
    let lengths = lengths.get(..used(lengths))?;
    let mut out = Vec::new();
    let mut previous = None;
    let mut rest = lengths;
    while let Some(&length) = rest.first() {
        let same = rest.iter().take_while(|&&next| next == length).count();
        let limit = if length == 0 { 138 } else if previous == Some(length) { 6 } else { 7 };
        let count = same.min(limit);
        let least = if length != 0 && previous != Some(length) { 4 } else { 3 };
        let times = u32::clamped(count);
        let repeated = |code, from: u32, bits| Symbol { code, extra: times.saturating_sub(from), bits };
        let plain = Symbol { code: usize::from(length), extra: 0, bits: 0 };
        if count < least {
            out.extend(core::iter::repeat_n(plain, count));
        } else if length != 0 {
            let mut from = 3;
            if previous != Some(length) {
                out.push(plain);
                from = 4;
            }
            out.push(repeated(16, from, 2));
        } else if count <= 10 {
            out.push(repeated(17, 3, 3));
        } else {
            out.push(repeated(18, 11, 7));
        }
        previous = Some(length);
        rest = rest.get(count..)?;
    }
    Some(out)
}

/// 最後の使う符号までの数。
fn used(lengths: &[u8]) -> usize {
    (1..=lengths.len()).rev().zip(lengths.iter().rev()).find(|&(_, &length)| length != 0).map(|(count, _)| count).absent(Absent::Empty, 0)
}

/// 記号の数。
fn counted(size: usize, codes: impl Iterator<Item = usize>) -> Vec<u32> {
    let mut counts = vec![0_u32; size];
    for code in codes {
        if let Some(count) = counts.get_mut(code) {
            *count = count.saturating_add(1);
        }
    }
    counts
}

/// 数 `counts` の記号を長さ `lengths` の符号で書くビット数 (余りを除く)。
fn cost(counts: &[u32], lengths: &[u8]) -> u64 {
    counts.iter().zip(lengths).map(|(&count, &length)| u64::from(count).saturating_mul(u64::from(length))).sum()
}

/// 固定の符号の長さ。
fn fixed() -> (Vec<u8>, Vec<u8>) {
    let literal = (0..288).map(|code| match code {
        144..=255 => 9,
        256..=279 => 7,
        _ => 8,
    }).collect();
    (literal, vec![5; 30])
}

/// 塊の中身を符号 `literal`・`distance` で書く。
fn body(bits: &mut Bits, symbols: &[(Symbol, Option<Symbol>)], literal: &[u8], distance: &[u8]) -> Option<()> {
    let (literals, distances) = (codes(literal), codes(distance));
    let mut put = |table: &[(u32, u32)], symbol: Symbol| {
        let (code, count) = *table.get(symbol.code)?;
        bits.put(code, count);
        bits.put(symbol.extra, symbol.bits);
        Some(())
    };
    for &(first, second) in symbols {
        put(&literals, first)?;
        if let Some(second) = second {
            put(&distances, second)?;
        }
    }
    put(&literals, Symbol { code: END, extra: 0, bits: 0 })
}

/// 塊の符号の表の、書く形。
struct Header {
    literals: usize,
    distances: usize,
    order: usize,
    widths: Vec<u8>,
    runs: Vec<Symbol>,
    /// 表を書くビット数。
    cost: u64,
}

fn header(literal: &[u8], distance: &[u8]) -> Option<Header> {
    let mut all = runs(literal)?;
    all.extend(runs(distance)?);
    let counts = counted(19, all.iter().map(|symbol| symbol.code));
    let widths = lengths(&counts, 7)?;
    let order = used(&ORDER.iter().map(|&code| widths.get(code).copied()).collect::<Option<Vec<u8>>>()?).max(4);
    let extra: u64 = all.iter().map(|symbol| u64::from(symbol.bits)).sum();
    let size = cost(&counts, &widths).saturating_add(extra).saturating_add(len64(order).saturating_mul(3)).saturating_add(14);
    Some(Header { literals: used(literal), distances: used(distance), order, widths, runs: all, cost: size })
}

impl Header {
    fn write(&self, bits: &mut Bits) -> Option<()> {
        bits.put(u32::clamped(self.literals.saturating_sub(257)), 5);
        bits.put(u32::clamped(self.distances.saturating_sub(1)), 5);
        bits.put(u32::clamped(self.order.saturating_sub(4)), 4);
        for &code in ORDER.iter().take(self.order) {
            bits.put(u32::from(*self.widths.get(code)?), 3);
        }
        let table = codes(&self.widths);
        for run in &self.runs {
            let (code, count) = *table.get(run.code)?;
            bits.put(code, count);
            bits.put(run.extra, run.bits);
        }
        Some(())
    }
}

/// 記号の並び `tokens` の一塊を書く。`raw` は元のバイトで、無圧縮にできないときは無い。
pub(super) fn block(bits: &mut Bits, tokens: &[Token], raw: Option<&[u8]>, place: Place) -> Option<()> {
    let symbols = symbols(tokens)?;
    let literal_counts = counted(286, symbols.iter().map(|(first, _)| first.code).chain([END]));
    let distance_counts = counted(30, symbols.iter().filter_map(|(_, second)| second.map(|symbol| symbol.code)));
    let (literal, distance) = (lengths(&literal_counts, 15)?, lengths(&distance_counts, 15)?);
    let extra: u64 = symbols.iter().map(|(first, second)| u64::from(first.bits).saturating_add(second.map(|symbol| u64::from(symbol.bits)).absent(Absent::Omitted, 0))).sum();
    let header = header(&literal, &distance)?;
    let (fixed_literal, fixed_distance) = fixed();
    let packed = |size: u64| size.saturating_add(10) >> 3;
    let fixed_size = packed(cost(&literal_counts, &fixed_literal).saturating_add(cost(&distance_counts, &fixed_distance)).saturating_add(extra));
    let own_size = packed(cost(&literal_counts, &literal).saturating_add(cost(&distance_counts, &distance)).saturating_add(extra).saturating_add(header.cost));
    let best = own_size.min(fixed_size);
    let last = match place {
        Place::Middle => 0,
        Place::Last => 1,
    };
    bits.put(last, 1);
    match raw.and_then(|raw| u16::try_from(raw.len()).ok().filter(|&length| u64::from(length).saturating_add(4) <= best).map(|length| (raw, length))) {
        Some((raw, length)) => {
            bits.put(0, 2);
            bits.align();
            bits.put(u32::from(length), 16);
            bits.put(u32::from(!length), 16);
            for &byte in raw {
                bits.put(u32::from(byte), 8);
            }
        }
        None if fixed_size == best => {
            bits.put(1, 2);
            body(bits, &symbols, &fixed_literal, &fixed_distance)?;
        }
        None => {
            bits.put(2, 2);
            header.write(bits)?;
            body(bits, &symbols, &literal, &distance)?;
        }
    }
    Some(())
}
