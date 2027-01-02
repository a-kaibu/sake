//! libSystem のホストの呼び出しの番号と、stdio の標準出力の溜め方。ゲストのメモリもファイルも知らない計算。
//!
//! libSystem の stdio と確保の関数はホストの呼び出し ([`CLASS`] の番号の `syscall`) で、中身は実行の側が持つ。
//! 溜め方は macOS の答え: パイプの標準出力の入れ物は [`BUFFER`] バイト ([`Buffer::push`])。

use core::num::NonZeroUsize;

mod function;

pub use function::{Function, Codec, Locking, Spawning, Zone, Unwind, Hashing};

/// ホストの呼び出しの種類の印 (RAX の上の 8 ビット)。XNU のどの種類でもない。libSystem の頁の外の `syscall` では意味を持たない。
pub const CLASS: u32 = 0x7F00_0000;

/// パイプに書くストリーム (標準出力) が溜める長さ。
pub const BUFFER: usize = 16384;
/// ファイルに書くストリームが溜める長さ (ボリュームの `st_blksize`)。
pub const BLOCK: usize = 4096;

/// 外れた `assert` の中身。
#[derive(Clone, Copy, Debug)]
pub struct Assertion<'a> {
    /// 式。
    pub expression: &'a [u8],
    /// 関数の名前。コンパイラが渡さなければ無い。
    pub function: Option<&'a [u8]>,
    /// ファイルの名前。
    pub file: &'a [u8],
    /// 行。
    pub line: i32,
}

/// `__assert_rtn` が標準エラー出力に書く行。
///
/// # 契約
/// - 後: 関数があれば式・関数・ファイル・行を順に並べた一行、無ければファイルと行から始まる古い形の一行 @test(an_assertion_names_its_place)
#[must_use]
pub fn assertion(failed: Assertion<'_>) -> Vec<u8> {
    let Assertion { expression, function, file, line } = failed;
    match function {
        Some(function) => [&b"Assertion failed: ("[..], expression, b"), function ", function, b", file ", file, format!(", line {line}.\n").as_bytes()].concat(),
        // (macOS の答え、kikizake の組 dynamic)
        None => [file, format!(":{line}: failed assertion `").as_bytes(), expression, b"'\n"].concat(),
    }
}

/// ストリームの、まだ書いていない分。溜める長さはパイプなら [`BUFFER`]、ファイルなら [`BLOCK`]。
#[derive(Clone, Debug)]
pub struct Buffer {
    held: Vec<u8>,
    size: NonZeroUsize,
}

impl Default for Buffer {
    /// パイプに書くストリームの入れ物。
    fn default() -> Buffer {
        Buffer::new(NonZeroUsize::MIN.saturating_add(BUFFER.saturating_sub(1)))
    }
}

impl Buffer {
    /// `size` バイト溜める、空の入れ物。
    #[must_use]
    pub const fn new(size: NonZeroUsize) -> Buffer {
        Buffer { held: Vec::new(), size }
    }

    /// ファイルに書くストリームの入れ物。
    #[must_use]
    pub const fn file() -> Buffer {
        Buffer::new(NonZeroUsize::MIN.saturating_add(BLOCK.saturating_sub(1)))
    }

    /// stdio の渡す一つ分 `bytes` を足し、今書く分を返す。溜めた分があって入りきらなければ、入れ物を埋めて書く。溜めた分が
    /// 無く入れ物の長さ以上なら、その倍数はそのまま書く。
    ///
    /// # 契約
    /// - 後: 返した分と残りを続けると、足した順の全て。残りは入れ物の長さ以下 @test(what_is_written_and_held_is_what_was_given)
    pub fn push(&mut self, mut bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        while !bytes.is_empty() {
            let size = self.size.get();
            let space = size.saturating_sub(self.held.len());
            let whole = bytes.len().saturating_sub(bytes.len() % self.size);
            if let Some((filling, rest)) = bytes.split_at_checked(space).filter(|(_, rest)| !self.held.is_empty() && !rest.is_empty()) {
                self.held.extend_from_slice(filling);
                out.append(&mut self.held);
                bytes = rest;
            } else if let Some((direct, rest)) = bytes.split_at_checked(whole).filter(|(direct, _)| self.held.is_empty() && !direct.is_empty()) {
                out.extend_from_slice(direct);
                bytes = rest;
            } else {
                self.held.extend_from_slice(bytes);
                bytes = &[];
            }
        }
        out
    }

    /// 溜めた分を全て取り出す。
    ///
    /// # 契約
    /// - 後: 残りは空 @test(what_is_written_and_held_is_what_was_given)
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }

    /// 溜めた長さ。
    #[must_use]
    pub const fn len(&self) -> usize {
        self.held.len()
    }

    /// 溜めた分が無い。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

#[cfg(test)]
mod tests;
