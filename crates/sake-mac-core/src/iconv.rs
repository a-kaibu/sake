//! libiconv の、UTF-8-MAC (濁点などを分けて書く UTF-8) から UTF-8 への変換のうち ASCII のもの。macOS 26 の記録
//! (kikizake の mac/objc/iconv) と同じ。ASCII は合成の相手が無いので、バイトがそのまま移る。

use sake_num::{host_len, len64, low_word};

/// `iconv_open` の引数のうち、この変換を指すもの。
pub const OPENED: (&[u8], &[u8]) = (b"UTF-8", b"UTF-8-MAC");

/// 出力の場所が足りないときの `errno` (`E2BIG`)。
pub const TOO_BIG: u8 = 7;

/// NULL の `iconv_close` の `errno` (`EBADF`)。libgit2 は、開いていない変換もこの形で閉じる。
pub const NO_CONVERTER: u8 = 9;

/// 一回の `iconv` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Converted {
    /// 移したバイト数 (読んだ数も書いた数も同じ)。
    pub moved: usize,
    /// 全部を移したか (移していなければ [`TOO_BIG`] で失敗する)。
    pub whole: bool,
}

/// `input` を `room` バイトの場所へ。ASCII でないバイトがあれば `None` (合成が要る)。
///
/// # 契約
/// - 後: ASCII なら、場所に入る分だけ移す @test(ascii_moves_as_far_as_the_room)
#[must_use]
pub fn ascii(input: &[u8], room: u64) -> Option<Converted> {
    input.is_ascii().then(|| {
        let whole = len64(input.len()) <= room;
        // (移しきれないとき、場所は入力より短いので 32 ビットに入る)
        let moved = if whole { input.len() } else { host_len(low_word(room)) };
        Converted { moved, whole }
    })
}

#[cfg(test)]
mod tests;
