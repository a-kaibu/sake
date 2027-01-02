//! 一回の `inflate` の呼び出しを、区切りごとの解読に分ける順。区切りをまたいでも、戻り値は一度に呼んだときと同じ。

use super::stream::Stream;
use super::{BUF_ERROR, OK};

/// 一度に読み書きするバイト数の上限。
pub const CHUNK: u32 = 0x1_0000;
/// 一度に読むバイト数の下限 (残りがそれより多いとき)。
const FEED: u32 = 0x400;

/// `inflate` の `flush` のうち、戻り値が変わる二つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// `Z_NO_FLUSH`・`Z_PARTIAL_FLUSH`・`Z_SYNC_FLUSH`・`Z_FULL_FLUSH`
    Running,
    /// `Z_FINISH`: 終わりまで解けなければ `Z_BUF_ERROR`。
    Finish,
}

/// `inflate` の戻りまでに残るものと、進んだ数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    /// 残りの入力。
    input: u32,
    /// 残りの出力の場所。
    room: u32,
    /// 呼び出しの `flush`。
    flush: Flush,
    /// 読んだ数。
    pub used: u64,
    /// 書いた数。
    pub made: u64,
}

/// 次の一区切りで渡す長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// 入力のバイト数。
    pub take: u32,
    /// 出力の場所のバイト数。
    pub room: u32,
}

/// 区切りを解いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// 読んだ数。
    pub used: u32,
    /// 書いた数。
    pub made: u32,
    /// `inflate` の戻り値。
    pub code: i32,
}

impl Pass {
    /// `stream` の `avail_in` バイトを読めて `avail_out` バイトを書ける呼び出し。
    ///
    /// # 契約
    /// - 後: まだ何も進んでいない @test(chunks_cover_the_call)
    #[must_use]
    pub const fn new(stream: &Stream, flush: Flush) -> Pass {
        Pass { input: stream.avail_in, room: stream.avail_out, flush, used: 0, made: 0 }
    }

    /// 次の区切り。
    ///
    /// # 契約
    /// - 後: 残りの入力と場所の、それぞれ [`CHUNK`] まで。入力は場所に見合う長さだけ (流れの後ろを何度も読み直さない)
    ///   @test(chunks_cover_the_call)
    #[must_use]
    pub fn chunk(&self) -> Chunk {
        let room = self.room.min(CHUNK);
        Chunk { take: self.input.min(room.max(FEED)), room }
    }

    /// `chunk` を解いて `progress` だけ進んだ後。まだ解くなら `Ok(())`、終わりなら戻り値。
    ///
    /// # 契約
    /// - 後: 区切りの入力か場所を使い切り、続きがあれば解き続ける @test(chunks_cover_the_call)
    /// - 後: 何も進まないか `Z_FINISH` で終わらなければ `Z_BUF_ERROR` @test(an_unfinished_call_says_what_zlib_says)
    ///
    /// # Errors
    /// 終わりなら、`inflate` の戻り値。
    pub fn after(&mut self, chunk: Chunk, progress: Progress) -> Result<(), i32> {
        self.input = self.input.saturating_sub(progress.used);
        self.room = self.room.saturating_sub(progress.made);
        self.used = self.used.saturating_add(u64::from(progress.used));
        self.made = self.made.saturating_add(u64::from(progress.made));
        let stuck = progress.used == 0 && progress.made == 0;
        let read_all = progress.used == chunk.take && self.input > 0;
        let wrote_all = progress.made == chunk.room && self.room > 0;
        if (progress.code == OK || progress.code == BUF_ERROR) && !stuck && (read_all || wrote_all) {
            return Ok(());
        }
        let quiet = progress.code == OK || (progress.code == BUF_ERROR && (self.used, self.made) != (0, 0));
        Err(if quiet {
            let idle = (self.used, self.made) == (0, 0);
            if idle || self.flush == Flush::Finish { BUF_ERROR } else { OK }
        } else {
            progress.code
        })
    }
}
