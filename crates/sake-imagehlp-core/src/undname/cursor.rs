//! 修飾名を読む位置、数、名前、語。

use sake_num::{Absent, OrAbsent as _};

use super::flag::{NO_LEADING_UNDERSCORES, NO_MS_KEYWORDS};
use super::types::Ty;

/// 入れ子の深さの上限。テンプレートの引数がテンプレートを名指し続ける名前で、ホストのスタックを使い切らないため。
const DEPTH_MAX: u32 = 64;

/// 覚える名前と引数の型の数。
pub(super) const REMEMBERED: usize = 10;

/// 修飾名の読み手。
pub(super) struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    flags: u32,
    /// 数字が指し直す名前。
    pub(super) names: Vec<Vec<u8>>,
    /// 数字が指し直す引数の型。
    pub(super) params: Vec<Ty>,
    depth: u32,
}

impl<'a> Reader<'a> {
    pub(super) const fn new(text: &'a [u8], flags: u32) -> Self {
        Self { text, at: 0, flags, names: Vec::new(), params: Vec::new(), depth: 0 }
    }

    /// 全て読んだか。
    pub(super) const fn done(&self) -> bool {
        self.at == self.text.len()
    }

    pub(super) const fn flag(&self, wanted: u32) -> bool {
        self.flags & wanted != 0
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    pub(super) fn peek_next(&self) -> Option<u8> {
        self.text.get(self.at.saturating_add(1)).copied()
    }

    /// まだ読んでいない並び。
    pub(super) fn rest(&self) -> &'a [u8] {
        self.text.get(self.at..).absent_default(Absent::PastEnd)
    }

    pub(super) fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.skip(1);
        Some(byte)
    }

    pub(super) const fn skip(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
    }

    /// 一つ戻る。
    pub(super) const fn back(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    /// 残りを読み捨てる。
    pub(super) const fn finish(&mut self) {
        self.at = self.text.len();
    }

    pub(super) const fn position(&self) -> usize {
        self.at
    }

    /// 次が `byte` なら読む。
    pub(super) fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.skip(1);
        }
        found
    }

    /// 次が `word` なら読む。
    pub(super) fn eat_str(&mut self, word: &[u8]) -> bool {
        let found = self.rest().starts_with(word);
        if found {
            self.skip(word.len());
        }
        found
    }

    pub(super) fn expect(&mut self, byte: u8) -> Option<()> {
        self.eat(byte).then_some(())
    }

    /// 深さを 1 増やして `body` を行う。深すぎれば `None`。
    pub(super) fn deeper<T>(&mut self, limit: u32, body: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.depth >= limit.min(DEPTH_MAX) {
            return None;
        }
        self.depth = self.depth.saturating_add(1);
        let out = body(self);
        self.depth = self.depth.saturating_sub(1);
        out
    }

    /// MS の語 (`__cdecl` や `__ptr64`)。旗のとおりに、そのままか、`__` を除くか、書かない。
    pub(super) fn keyword(&self, word: &str) -> Vec<u8> {
        if self.flag(NO_MS_KEYWORDS) {
            Vec::new()
        } else if self.flag(NO_LEADING_UNDERSCORES) {
            word.trim_start_matches('_').as_bytes().to_vec()
        } else {
            word.as_bytes().to_vec()
        }
    }

    /// 数。数字 1 字は 1 から 10、他は `A` から `P` の 16 進と `@`。`?` は負。
    pub(super) fn number(&mut self) -> Option<(bool, u64)> {
        let negative = self.eat(b'?');
        let mut byte = self.next()?;
        if byte.is_ascii_digit() {
            return Some((negative, u64::from(byte.wrapping_sub(b'0')).saturating_add(1)));
        }
        let mut value: u64 = 0;
        loop {
            match byte {
                b'A'..=b'P' => value = value.checked_mul(16)?.checked_add(u64::from(byte.wrapping_sub(b'A')))?,
                b'@' => return Some((negative, value)),
                _ => return None,
            }
            byte = self.next()?;
        }
    }

    /// 符号付きの数の文字。
    pub(super) fn signed(&mut self) -> Option<Vec<u8>> {
        let (negative, value) = self.number()?;
        let sign = if negative { "-" } else { "" };
        Some(format!("{sign}{value}").into_bytes())
    }

    /// 32 ビットの符号無しの数の文字 (負は補数)。
    pub(super) fn unsigned(&mut self) -> Option<Vec<u8>> {
        let (negative, value) = self.number()?;
        let value = if negative { (value & u64::from(u32::MAX)).wrapping_neg() & u64::from(u32::MAX) } else { value };
        Some(value.to_string().into_bytes())
    }

    /// 名前を覚える。
    pub(super) fn remember(&mut self, name: &[u8]) {
        if self.names.len() < REMEMBERED && !self.names.iter().any(|known| known == name) {
            self.names.push(name.to_vec());
        }
    }

    /// 数字の字が指す名前。
    pub(super) fn recall(&self, digit: u8) -> Option<Vec<u8>> {
        self.names.get(usize::from(digit.wrapping_sub(b'0'))).cloned()
    }

    /// `@` で終わる名前。
    pub(super) fn identifier(&mut self) -> Option<Vec<u8>> {
        let mut name = Vec::new();
        loop {
            let byte = self.next()?;
            if byte == b'@' {
                break;
            }
            if !(byte.is_ascii_alphanumeric() || b"_$<>-".contains(&byte) || byte >= 0x80) {
                return None;
            }
            name.push(byte);
        }
        (!name.is_empty()).then_some(name)
    }
}
