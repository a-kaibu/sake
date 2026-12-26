//! 世界の中の標準入力: 中身を切れ端に分け、切れ端の前でまだ届いていない間を作り、途中で失敗する。

use std::collections::VecDeque;

use sake_core::host::StorageError;
use sake_process::input::{Arrival, Input, Span};

/// 標準入力の届き方と、乱数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrivals {
    /// 一度に届くバイト数の上限 (無ければ全てが一度に届く)。
    pub chunk: Option<u32>,
    /// 一つの切れ端の前の、まだ届いていない回数。
    pub gaps: u32,
    /// この回数の問い合わせの後は、読めない。
    pub fails_after: Option<u32>,
    /// 乱数を作れない。
    pub random_fails: bool,
}

/// 世界の中の標準入力。
#[derive(Debug)]
pub struct Feed {
    /// 届く順の切れ端。`None` はまだ届いていない間。
    pieces: VecDeque<Option<Vec<u8>>>,
    asked: u32,
    arrivals: Arrivals,
}

impl Feed {
    pub(crate) fn new(data: &[u8], arrivals: Arrivals) -> Feed {
        let len = arrivals.chunk.and_then(|chunk| usize::try_from(chunk.max(1)).ok()).unwrap_or(data.len().max(1));
        let mut pieces = VecDeque::new();
        for piece in data.chunks(len) {
            pieces.extend((0..arrivals.gaps).map(|_| None));
            pieces.push_back(Some(piece.to_vec()));
        }
        Feed { pieces, asked: 0, arrivals }
    }

    /// 問い合わせを一回数える。
    fn ask(&mut self) -> Result<(), StorageError> {
        let asked = self.asked;
        self.asked = asked.saturating_add(1);
        if self.arrivals.fails_after.is_some_and(|after| asked >= after) { Err(StorageError::Failed) } else { Ok(()) }
    }
}

impl Input for Feed {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        self.ask()?;
        // (一つも届いていなければ、届くまで待つ)
        while matches!(self.pieces.front(), Some(None)) {
            self.pieces.pop_front();
        }
        Ok(match self.pieces.front() {
            Some(Some(piece)) => piece,
            Some(None) | None => &[],
        })
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        self.ask()?;
        loop {
            match self.pieces.front() {
                None => return Ok(Arrival::Ended),
                Some(Some(_)) => return Ok(Arrival::Bytes),
                Some(None) => {
                    self.pieces.pop_front();
                    if limit.is_some() {
                        return Ok(Arrival::Nothing);
                    }
                }
            }
        }
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        self.ask()?;
        Ok(self.pieces.len() <= 1)
    }

    fn consume(&mut self, count: usize) {
        if let Some(Some(piece)) = self.pieces.front_mut() {
            piece.drain(..count.min(piece.len()));
            if piece.is_empty() {
                self.pieces.pop_front();
            }
        }
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        if self.arrivals.random_fails {
            return Err(StorageError::Failed);
        }
        out.fill(7);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 終わりまで読んだ中身。待ち時間のある問い合わせと無い問い合わせを混ぜる。
    fn drain(feed: &mut Feed) -> Result<Vec<u8>, StorageError> {
        let mut read = Vec::new();
        loop {
            match feed.wait(Some(Span::from_nanos(1)))? {
                Arrival::Nothing => {}
                Arrival::Ended => return Ok(read),
                Arrival::Bytes => {
                    let piece = feed.arrived()?;
                    let taken = piece.len().min(2);
                    read.extend_from_slice(&piece[..taken]);
                    feed.consume(taken);
                }
            }
        }
    }

    #[test]
    fn every_way_of_arriving_carries_the_same_bytes() {
        let data = b"abcdefghij";
        for chunk in [None, Some(0), Some(1), Some(3), Some(100)] {
            for gaps in 0..3 {
                let mut feed = Feed::new(data, Arrivals { chunk, gaps, ..Arrivals::default() });
                assert_eq!(drain(&mut feed), Ok(data.to_vec()), "{chunk:?} {gaps}");
                assert_eq!(feed.arrived(), Ok(&b""[..]));
            }
        }
    }

    #[test]
    fn a_broken_input_stays_broken() {
        let mut feed = Feed::new(b"ab", Arrivals { fails_after: Some(1), random_fails: true, ..Arrivals::default() });
        assert!(feed.arrived().is_ok());
        assert_eq!(feed.arrived(), Err(StorageError::Failed));
        assert_eq!(feed.wait(None), Err(StorageError::Failed));
        assert_eq!(feed.random(&mut [0]), Err(StorageError::Failed));
    }
}
