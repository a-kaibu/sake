//! LZ77 の一致の探し方。zlib の遅延一致 (deflate_slow) で、ハッシュが CRC32C のもの。
//!
//! 段 4 (8 ビット以上) は 4 バイトを、段 7 (8 ビット未満) は 3 バイトをハッシュにする。

use sake_num::{Absent, OrAbsent, host_len};
use sake_save::Save;

use super::deflate::Effort;

/// 圧縮の記号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
        Effort::PackedFiltered => Level { key: 0x00ff_ffff, good: 8, lazy: 32, nice: 128, chain: 256, short_dropped: true },
    }
}

/// 一バイトずつの CRC32C (多項式 0x82F63B78) の表。
const CRC: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut rest: &mut [u32] = &mut table;
    let mut byte = 0_u32;
    while let Some((entry, tail)) = rest.split_first_mut() {
        let mut value = byte;
        let mut bit = 0_u32;
        while bit < 8 {
            value = (value >> 1) ^ (0x82f6_3b78 & (value & 1).wrapping_neg());
            bit = bit.wrapping_add(1);
        }
        *entry = value;
        byte = byte.wrapping_add(1);
        rest = tail;
    }
    table
}

/// 一致を探す途中の状態。データは後ろに足しながら [`Matcher::run`] を何度でも呼べて、足し方で記号は変わらない。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Matcher {
    /// ハッシュごとの最後の位置。位置 0 は「無い」を表す。
    head: Vec<u32>,
    /// 位置ごとの、同じハッシュの前の位置。
    earlier: Vec<u32>,
    /// 次に見る位置。
    at: usize,
    /// 一つ前の位置の一致の長さと始まり。
    length: usize,
    start: usize,
    /// 一つ前の位置のバイトを出していなければ、そのバイト。
    pending: Option<u8>,
}

/// 続きのバイトが届く前に位置を見るのに要る、先のバイトの数 (zlib の MIN_LOOKAHEAD)。
const LOOKAHEAD: usize = 262;

impl Matcher {
    pub(super) fn new() -> Self {
        Matcher { head: vec![0; 0x1_0000], earlier: Vec::new(), at: 0, length: 2, start: 0, pending: None }
    }

    /// 位置 `at` を表に入れ、同じハッシュの前の位置を返す。終わりより先のバイトは 0。
    fn insert(&mut self, data: &[u8], at: usize, key: u32) -> Option<usize> {
        let mut word = [0; 4];
        for (byte, &from) in word.iter_mut().zip(data.get(at..).into_iter().flatten()) {
            *byte = from;
        }
        let mut crc = 0_u32;
        for byte in (u32::from_le_bytes(word) & key).to_le_bytes() {
            let [low, ..] = crc.to_le_bytes();
            crc = (crc >> 8) ^ CRC.get(usize::from(low ^ byte))?;
        }
        let [low, high, ..] = crc.to_le_bytes();
        let head = self.head.get_mut(usize::from(u16::from_le_bytes([low, high])))?;
        let before = core::mem::replace(head, u32::try_from(at).ok()?);
        if self.earlier.len() <= at {
            self.earlier.resize(at.saturating_add(1), 0);
        }
        *self.earlier.get_mut(at)? = before;
        Some(host_len(before))
    }

    /// 位置 `at` で `first` から鎖をたどり、`held` より長い一致があればその長さと位置。
    fn longest(&self, data: &[u8], level: Level, first: usize, (held, reach): (usize, usize)) -> Option<(usize, Option<usize>)> {
        let mut left = if held >= level.good { level.chain >> 2 } else { level.chain };
        let limit = self.at.saturating_sub(reach);
        let enough = level.nice.min(data.len().saturating_sub(self.at));
        let (mut best, mut found, mut from) = (held, None, first);
        loop {
            let length = common(data, from, self.at)?;
            if length > best {
                (best, found) = (length, Some(from));
                if length >= enough {
                    break;
                }
            }
            from = host_len(*self.earlier.get(from)?);
            left = left.saturating_sub(1);
            if from <= limit || left == 0 {
                break;
            }
        }
        Some((best.min(data.len().saturating_sub(self.at)), found))
    }

    /// 今の位置を一つ見て、決まった記号があれば `out` に足す。`reach` は一致の距離の上限。
    fn step(&mut self, data: &[u8], level: Level, reach: usize, out: &mut Vec<Token>) -> Option<()> {
        let at = self.at;
        let byte = *data.get(at)?;
        let first = if data.len().saturating_sub(at) >= 3 { self.insert(data, at, level.key)? } else { 0 };
        let (held, held_start) = (self.length, self.start);
        self.length = 2;
        if first != 0 && held < level.lazy && at.saturating_sub(first) <= reach {
            let (found, from) = self.longest(data, level, first, (held, reach))?;
            self.start = from.absent(Absent::NotFound, self.start);
            let far = found == 3 && at.saturating_sub(self.start) > 4096;
            self.length = if found <= 5 && (level.short_dropped || far) { 2 } else { found };
        }
        if held >= 3 && self.length <= held {
            // 前の位置の一致を出し、一致の中の位置も表に入れる。
            let distance = at.saturating_sub(1).saturating_sub(held_start);
            out.push(Token::Match { length: u16::try_from(held).ok()?, distance: u16::try_from(distance).ok()? });
            let end = at.saturating_add(held).saturating_sub(1);
            for inside in at.saturating_add(1)..end {
                if data.len().saturating_sub(inside) >= 3 {
                    self.insert(data, inside, level.key)?;
                }
            }
            (self.at, self.length, self.pending) = (end, 2, None);
        } else {
            out.extend(self.pending.map(Token::Literal));
            self.pending = Some(byte);
            self.at = at.saturating_add(1);
        }
        Some(())
    }

    /// `data` の見られる所まで記号を `out` に足す。`ended` でなければ、先が [`LOOKAHEAD`] に足りない位置は残す。
    pub(super) fn run(&mut self, data: &[u8], (effort, reach): (Effort, usize), ended: bool, out: &mut Vec<Token>) -> Option<()> {
        let level = level(effort);
        while self.at < data.len() && (ended || data.len().saturating_sub(self.at) >= LOOKAHEAD) {
            self.step(data, level, reach, out)?;
        }
        Some(())
    }

    /// 終わりに、まだ出していない一バイト。
    pub(super) const fn tail(&self) -> Option<u8> {
        self.pending
    }
}

/// 位置 `at` と `from` から同じ並びの長さ (258 まで)。
fn common(data: &[u8], from: usize, at: usize) -> Option<usize> {
    Some(data.get(from..)?.iter().zip(data.get(at..)?).take(258).take_while(|(a, b)| a == b).count())
}
