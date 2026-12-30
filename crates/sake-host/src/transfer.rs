//! ファイルとの受け渡し。

use super::*;

/// [`Payload::filled`] が置き場を一度の確保で作る長さの上限。
const ONE_ALLOCATION: usize = 1 << 12;

/// 記憶域への非同期の要求。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Transfer {
    /// `offset` から最大 `len` バイト読む。
    Read {
        /// ファイル。
        file: FileToken,
        /// 位置。
        offset: u64,
        /// 最大のバイト数。
        len: u32,
    },
    /// `offset` へ `data` を書く。
    Write {
        /// ファイル。
        file: FileToken,
        /// 位置。
        offset: u64,
        /// 内容。
        data: Payload,
    },
    /// ファイルの長さを `len` にする (切り詰めるか、0 で伸ばす。SetEndOfFile)。転送量は 0。
    Resize {
        /// ファイル。
        file: FileToken,
        /// 新しい長さ。
        len: u64,
    },
}

/// 書き込みの内容: 要求を出した時点のゲストのメモリの写し (一つの不変のバッファ) と、まだ書いていない
/// 部分の始まり。
///
/// 非同期の書き込みの間にゲストは元のメモリを変え・解放しうるので、要求の時点の内容を持つ。短い転送の
/// 続き ([`Transfer::after`]) と、ホストへ渡す写し (clone) はバッファを共有し、始まりだけを進める:
/// N バイトを c バイトずつ終えるホストでも、写すのは最初の N バイトだけ (続きごとに残りを写すと
/// O(N²/c)。レビュー ada52fb7 §2)。
#[derive(Clone, Debug, Save)]
#[save(valid = |payload: &Payload| payload.start <= payload.whole.len())]
pub struct Payload {
    whole: std::rc::Rc<[u8]>,
    start: usize,
}

impl Payload {
    /// `bytes` の全体。
    ///
    /// # 契約
    /// - 後: `bytes` の全体を内容とする (写しは作らない) @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Payload {
        Payload { whole: bytes.into(), start: 0 }
    }

    /// `len` バイトの内容を `fill` で埋めて作る。[`ONE_ALLOCATION`] バイトまでは内容の置き場を一度だけ確保する
    /// ([`Payload::new`] は `Vec` から写すので二度になる)。それより大きいと、置き場を 0 で埋める費用が長さに比例して
    /// かかるので (`Rc` は 0 の頁を確保できない)、`Vec` で受けて写す。
    ///
    /// # 契約
    /// - 拒む: `fill` が断れば、その値
    /// - 後: 0 で始めた `len` バイトを `fill` が書いたものを内容とする @test(a_filled_payload_holds_what_was_written)
    pub fn filled<E>(len: usize, fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Payload, E> {
        if len > ONE_ALLOCATION {
            let mut bytes = vec![0; len];
            fill(&mut bytes)?;
            return Ok(Payload::new(bytes));
        }
        let mut whole: std::rc::Rc<[u8]> = std::iter::repeat_n(0, len).collect();
        fill(std::rc::Rc::make_mut(&mut whole))?;
        Ok(Payload { whole, start: 0 })
    }

    /// まだ書いていない内容。
    ///
    /// # 契約
    /// - 後: 始まりから終わりまでの内容 @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.whole.get(self.start..).absent(Absent::PastEnd, &[])
    }

    /// 先頭の `done` バイトの後 (バッファを共有する)。
    ///
    /// # 契約
    /// - 拒む: `done` が長さを超えれば `None` @test(a_continuation_starts_where_the_moved_bytes_end)
    /// - 後: 始まりを `done` 進めた内容。バッファは写さない @test(a_partly_completed_write_copies_its_data_once)
    fn skip(&self, done: usize) -> Option<Payload> {
        let start = self.start.checked_add(done).filter(|start| *start <= self.whole.len())?;
        Some(Payload { whole: std::rc::Rc::clone(&self.whole), start })
    }
}

impl PartialEq for Payload {
    /// 内容が同じ (バッファの共有や始まりの位置によらない)。
    fn eq(&self, other: &Payload) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for Payload {}

impl Transfer {
    /// 先頭の `done` バイトを転送し終えた後の続き (短い転送の続きとしてランタイムが出す形)。
    ///
    /// # 契約
    /// - 拒む: `done` が長さを超えるか、位置が u64 を超えれば `None` @test(a_continuation_starts_where_the_moved_bytes_end)
    /// - 後: 位置を `done` 進め、長さ (書き込みなら内容の先頭) を `done` 減らした続き。長さを変える要求は `done` が 0 のときだけ同じ要求 (運ぶバイトが無い)。`after(a)` の `after(b)` は `after(a + b)` @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    pub fn after(&self, done: u64) -> Option<Transfer> {
        match self {
            Transfer::Read { file, offset, len } => Some(Transfer::Read {
                file: *file,
                offset: offset.checked_add(done)?,
                len: len.checked_sub(u32::try_from(done).ok()?)?,
            }),
            Transfer::Write { file, offset, data } => Some(Transfer::Write {
                file: *file,
                offset: offset.checked_add(done)?,
                data: data.skip(usize::try_from(done).ok()?)?,
            }),
            Transfer::Resize { file, len } => (done == 0).then_some(Transfer::Resize { file: *file, len: *len }),
        }
    }
}

/// ホストへ出した一つの転送の識別。一つの I/O 要求は、短い転送の続きとして複数の転送に
/// 分かれることがある。`part` で、同じ要求の前の転送の (遅れた・重複した) 通知と区別する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket {
    /// kome の要求。
    pub io: IoId,
    /// 要求の中での番号。0 から数える。
    pub part: u32,
}

/// 終端した転送。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// 転送。
    pub ticket: Ticket,
    /// 結果。
    pub outcome: IoOutcome,
    /// 読んだ内容 (読み出しが成功したときだけ中身がある)。
    pub data: Vec<u8>,
}
