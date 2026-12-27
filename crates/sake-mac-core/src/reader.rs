//! 読むストリームの入れ物と、`fseek` のときに記述子をどこへ動かすか。ゲストのメモリもファイルも知らない計算。
//!
//! 読み込みは [`BLOCK`] バイトずつで、`fseek` は入れ物の中なら記述子を動かさず、外なら位置を含むブロックを読み直す (macOS の
//! 答え、kikizake の組 `dynamic`)。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

use crate::stdio::BLOCK;

/// 最後に読んだブロックと、その中の呼んだ側に渡した長さ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reader {
    block: Vec<u8>,
    taken: usize,
    /// `ungetc` で戻したバイト (次に読むものが先頭)。`fseek` で捨てる。
    pushed: Vec<u8>,
    /// 戻したバイトから今渡した分。
    given: Vec<u8>,
}

/// `fseek` の動かし方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// 記述子は動かさない。
    Within,
    /// 記述子を `at` に動かす。
    Move(u64),
    /// 記述子を `at` に動かし、ブロックを読んで [`Reader::realigned`] に渡す (`skip` は 0 でない)。
    Refill {
        /// ブロックの始まり。
        at: u64,
        /// 位置はブロックの始まりからこれだけ後ろ。
        skip: usize,
    },
}

/// 移る先と、今の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    /// 移る先。
    pub target: u64,
    /// 記述子の位置。
    pub offset: u64,
}

impl Reader {
    /// まだ渡していない分。
    #[must_use]
    pub fn ahead(&self) -> &[u8] {
        if !self.pushed.is_empty() {
            return &self.pushed;
        }
        self.block.get(self.taken..).absent(Absent::PastEnd, &[])
    }

    /// まだ渡していない分の先頭から、`most` バイトまで渡す。
    ///
    /// # 契約
    /// - 後: 返した分は `ahead` の先頭で、`ahead` はその後ろになる @test(a_reader_returns_the_file_in_order)
    pub fn take(&mut self, most: usize) -> &[u8] {
        if !self.pushed.is_empty() {
            let count = self.pushed.len().min(most);
            self.given = self.pushed.drain(..count).collect();
            return &self.given;
        }
        let from = self.taken;
        let count = self.ahead().len().min(most);
        self.taken = from.saturating_add(count);
        self.block.get(from..self.taken).absent(Absent::PastEnd, &[])
    }

    /// `ungetc`: `byte` を次に読むものにする。
    ///
    /// # 契約
    /// - 後: 次の `take` は `byte` から始まる @test(a_byte_put_back_is_read_first)
    pub fn put_back(&mut self, byte: u8) {
        self.pushed.insert(0, byte);
    }

    /// `ungetc` で戻してまだ読んでいないバイトがあるか。
    #[must_use]
    pub const fn has_put_back(&self) -> bool {
        !self.pushed.is_empty()
    }

    /// まだ渡していない全ての長さ (戻したバイトとブロックの残り)。
    #[must_use]
    pub const fn waiting(&self) -> usize {
        self.pushed.len().saturating_add(self.block.len().saturating_sub(self.taken))
    }

    /// 記述子から読んだ次のブロックを入れる。
    pub fn filled(&mut self, block: Vec<u8>) {
        self.block = block;
        self.taken = 0;
    }

    /// 入れ物を空にする。
    pub fn clear(&mut self) {
        self.filled(Vec::new());
        self.pushed.clear();
    }

    /// 記述子の位置から、移る先へ移る方法。
    ///
    /// # 契約
    /// - 後: 移る先が最後に読んだブロックの中なら `Within`、他はブロックの境目へ動かす (`Move` か `Refill`) @test(a_reader_returns_the_file_in_order)
    pub fn seek(&mut self, Seek { target, offset }: Seek) -> Plan {
        let length = u64::clamped(self.block.len());
        let start = offset.saturating_sub(length);
        if target >= start && target < offset {
            self.pushed.clear();
            self.taken = usize::clamped(target.saturating_sub(start));
            return Plan::Within;
        }
        self.clear();
        let size = u64::clamped(BLOCK);
        let skip = target.checked_rem(size).absent(Absent::DividedByZero, 0);
        let at = target.saturating_sub(skip);
        match usize::clamped(skip) {
            0 => Plan::Move(at),
            skip => Plan::Refill { at, skip },
        }
    }

    /// [`Plan::Refill`] で読んだ `block` を入れ、`skip` バイト進める。足りなければ false (記述子を位置へ直接動かす)。
    pub fn realigned(&mut self, block: Vec<u8>, skip: usize) -> bool {
        let enough = block.len() >= skip;
        if enough {
            self.filled(block);
            self.taken = skip;
        } else {
            self.clear();
        }
        enough
    }
}

#[cfg(test)]
mod tests;
