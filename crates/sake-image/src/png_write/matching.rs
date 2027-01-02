//! LZ77 の一致の探し方。zlib の遅延一致 (deflate_slow) で、ハッシュが CRC32C のもの。
//!
//! 段 4 (8 ビット以上) は 4 バイトを、段 7 (8 ビット未満) は 3 バイトをハッシュにする。

use sake_num::{Absent, OrAbsent};

use super::deflate::Effort;

/// 圧縮の記号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token {
    /// そのままのバイト。
    Literal(u8),
    /// `distance` 前からの `length` バイトの写し。
    Match {
        /// 長さ (3 から 258)。
        length: u16,
        /// 距離。
        distance: u16,
    },
}

/// 記号の並びが表すバイト数。
pub(super) fn spanned(tokens: &[Token]) -> usize {
    tokens.iter().map(|token| match *token {
        Token::Literal(_) => 1,
        Token::Match { length, .. } => usize::from(length),
    }).sum()
}

/// 探し方の強さ。
#[derive(Clone, Copy)]
struct Level {
    /// ハッシュにするバイト数を選ぶ覆い。
    key: u32,
    good: usize,
    lazy: usize,
    nice: usize,
    chain: u32,
    /// 長さ 5 以下の一致を捨てる (Z_FILTERED)。
    short_dropped: bool,
}

const fn level(effort: Effort) -> Level {
    match effort {
        Effort::Filtered => Level { key: u32::MAX, good: 4, lazy: 4, nice: 16, chain: 16, short_dropped: true },
        Effort::Palette => Level { key: u32::MAX, good: 4, lazy: 4, nice: 16, chain: 16, short_dropped: false },
        Effort::Packed => Level { key: 0x00ff_ffff, good: 8, lazy: 32, nice: 128, chain: 256, short_dropped: false },
    }
}

/// 一バイト分の CRC32C (多項式 0x82F63B78)。
fn crc_byte(crc: u32, byte: u8) -> u32 {
    let mut value = crc ^ u32::from(byte);
    for _ in 0..8 {
        value = (value >> 1) ^ (0x82f6_3b78 & (value & 1).wrapping_neg());
    }
    value
}

/// ハッシュの表。位置 0 は「無い」を表す。
struct Chains {
    table: [u32; 256],
    head: Vec<usize>,
    earlier: Vec<usize>,
    key: u32,
}

impl Chains {
    fn new(length: usize, key: u32) -> Self {
        let mut table = [0; 256];
        for (entry, byte) in table.iter_mut().zip(0..=u8::MAX) {
            *entry = crc_byte(0, byte);
        }
        Chains { table, head: vec![0; 0x1_0000], earlier: vec![0; length], key }
    }

    /// 位置 `at` を表に入れ、同じハッシュの前の位置を返す。終わりより先のバイトは 0。
    fn insert(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let mut word = [0; 4];
        for (byte, &from) in word.iter_mut().zip(data.get(at..).into_iter().flatten()) {
            *byte = from;
        }
        let mut crc = 0_u32;
        for byte in (u32::from_le_bytes(word) & self.key).to_le_bytes() {
            let [low, ..] = crc.to_le_bytes();
            crc = (crc >> 8) ^ self.table.get(usize::from(low ^ byte))?;
        }
        let [low, high, ..] = crc.to_le_bytes();
        let head = self.head.get_mut(usize::from(u16::from_le_bytes([low, high])))?;
        let before = core::mem::replace(head, at);
        *self.earlier.get_mut(at)? = before;
        Some(before)
    }
}

/// 位置 `at` と `from` から同じ並びの長さ (258 まで)。
fn common(data: &[u8], from: usize, at: usize) -> Option<usize> {
    Some(data.get(from..)?.iter().zip(data.get(at..)?).take(258).take_while(|(a, b)| a == b).count())
}

/// 位置 `at` で `first` から鎖をたどり、`held` より長い一致があればその長さと位置。
fn longest(data: &[u8], chains: &Chains, level: Level, (at, first): (usize, usize), (held, reach): (usize, usize)) -> Option<(usize, Option<usize>)> {
    let mut left = if held >= level.good { level.chain >> 2 } else { level.chain };
    let limit = at.saturating_sub(reach);
    let enough = level.nice.min(data.len().saturating_sub(at));
    let (mut best, mut found, mut from) = (held, None, first);
    loop {
        let length = common(data, from, at)?;
        if length > best {
            (best, found) = (length, Some(from));
            if length >= enough {
                break;
            }
        }
        from = *chains.earlier.get(from)?;
        left = left.saturating_sub(1);
        if from <= limit || left == 0 {
            break;
        }
    }
    Some((best.min(data.len().saturating_sub(at)), found))
}

/// `data` の記号の並びと、最後に余った一バイト。`reach` は一致の距離の上限。
pub(super) fn tokens(data: &[u8], effort: Effort, reach: usize) -> Option<(Vec<Token>, Option<u8>)> {
    let level = level(effort);
    let mut chains = Chains::new(data.len(), level.key);
    let mut out = Vec::new();
    // 一つ前の位置の一致 (長さと始まり) と、その位置のバイトを出していないか。
    let (mut length, mut start, mut pending) = (2, 0, None);
    let mut at = 0;
    while let Some(&byte) = data.get(at) {
        let first = if data.len().saturating_sub(at) >= 3 { chains.insert(data, at)? } else { 0 };
        let (held, held_start) = (length, start);
        length = 2;
        if first != 0 && held < level.lazy && at.saturating_sub(first) <= reach {
            let (found, from) = longest(data, &chains, level, (at, first), (held, reach))?;
            start = from.absent(Absent::NotFound, start);
            let far = found == 3 && at.saturating_sub(start) > 4096;
            length = if found <= 5 && (level.short_dropped || far) { 2 } else { found };
        }
        if held >= 3 && length <= held {
            // 前の位置の一致を出し、一致の中の位置も表に入れる。
            let distance = at.saturating_sub(1).saturating_sub(held_start);
            out.push(Token::Match { length: u16::try_from(held).ok()?, distance: u16::try_from(distance).ok()? });
            let end = at.saturating_add(held).saturating_sub(1);
            for inside in at.saturating_add(1)..end {
                if data.len().saturating_sub(inside) >= 3 {
                    chains.insert(data, inside)?;
                }
            }
            (at, length, pending) = (end, 2, None);
        } else {
            out.extend(pending.map(Token::Literal));
            pending = Some(byte);
            at = at.saturating_add(1);
        }
    }
    Some((out, pending))
}
