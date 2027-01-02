//! `readv`・`writev` の `struct iovec` の列と、読み書きの番地の組。

use sake_geom::Span;

/// `struct iovec` の大きさ (番地と長さ)。
pub const ENTRY: usize = 16;
/// 一度に渡せる `struct iovec` の数 (`UIO_MAXIOV`)。
const MOST: usize = 1024;

/// `int` の `iovcnt` が渡せる数なら、その数。0 以下と 1024 より大きい数は渡せない (EINVAL)。
///
/// # 契約
/// - 後: 1 以上 1024 以下なら数 @test(the_count_is_one_to_1024)
#[must_use]
pub fn entries(count: i32) -> Option<usize> {
    usize::try_from(count).ok().filter(|&count| (1..=MOST).contains(&count))
}

/// 読み書きする番地の列。長さの合計は 64 ビットに収まる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffers {
    spans: Vec<Span<u64>>,
    total: u64,
}

impl Buffers {
    /// 一つの番地の範囲 (`read`・`write`・`send`・`recv`)。
    #[must_use]
    pub fn one(span: Span<u64>) -> Self {
        Self { spans: vec![span], total: span.len }
    }

    /// `struct iovec` の列のバイトを読む。長さの合計が 64 ビットを超えるか、列が半端なら `None`。
    ///
    /// # 契約
    /// - 後: 順に並んだ番地と長さ、と長さの合計 @test(entries_are_read_in_order)
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (rows, rest) = bytes.as_chunks::<ENTRY>();
        if !rest.is_empty() {
            return None;
        }
        let mut spans = Vec::with_capacity(rows.len());
        let mut total = 0_u64;
        for row in rows {
            let span = Span { start: u64::from_le_bytes(sake_num::field(row, 0)), len: u64::from_le_bytes(sake_num::field(row, 8)) };
            total = total.checked_add(span.len)?;
            spans.push(span);
        }
        Some(Self { spans, total })
    }

    /// 番地の範囲の列。
    #[must_use]
    pub fn spans(&self) -> &[Span<u64>] {
        &self.spans
    }

    /// 長さの合計。
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }

    /// `len` バイトを番地の順に配るときの、行き先の番地と、そこに置くバイトの位置。長さの残らない範囲は出ない。
    ///
    /// # 契約
    /// - 後: 位置は続いていて、合わせて `len` と合計の小さい方 @test(pieces_cover_the_bytes_in_order)
    #[must_use]
    pub fn pieces(&self, len: usize) -> Vec<(u64, core::ops::Range<usize>)> {
        let mut pieces = Vec::new();
        let mut at = 0_usize;
        for span in &self.spans {
            // (残りを超えない大きさなので、変換は失敗しない)
            let Ok(take) = usize::try_from(span.len.min(sake_num::len64(len.saturating_sub(at)))) else { break };
            if take == 0 {
                continue;
            }
            let range = at..at.saturating_add(take);
            at = range.end;
            pieces.push((span.start, range));
        }
        pieces
    }
}

#[cfg(test)]
mod tests;
