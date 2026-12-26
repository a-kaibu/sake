//! 二つの実行の間のパイプ: 書いた順のバイトと、両側が閉じたか。

use sake::host::{StorageError, Written};
use sake_host_native::Receiver;
use sake_mac::input::{Arrival, Input, Span};

/// パイプ。書く側は [`Channel::push`]、読む側は [`Input`]。
#[derive(Debug, Default)]
pub(crate) struct Channel {
    bytes: Vec<u8>,
    /// `bytes` の中で読み終えた長さ。
    done: usize,
    /// 書く側が閉じた。
    closed: bool,
    /// 読む側が居なくなった。
    abandoned: bool,
}

impl Channel {
    /// 届いていて読んでいないバイト (待たない)。
    pub(crate) fn pending(&self) -> &[u8] {
        self.bytes.get(self.done..).unwrap_or(&[])
    }

    /// 書く側が閉じたか。
    pub(crate) const fn is_closed(&self) -> bool {
        self.closed
    }

    /// 読んでいない長さ。
    pub(crate) const fn len(&self) -> usize {
        self.bytes.len().saturating_sub(self.done)
    }

    /// 読む側が待つしかないか (何も無く、書く側も開いている)。
    pub(crate) const fn is_starved(&self) -> bool {
        self.len() == 0 && !self.closed
    }

    /// 後ろへ書く。読む側が居なければ [`Written::Unread`]。
    pub(crate) fn push(&mut self, data: &[u8]) -> Written {
        if self.abandoned {
            return Written::Unread;
        }
        self.bytes.drain(..self.done.min(self.bytes.len()));
        self.done = 0;
        self.bytes.extend_from_slice(data);
        Written::All
    }

    /// 書く側を閉じる。
    pub(crate) const fn close(&mut self) {
        self.closed = true;
    }

    /// 読む側が居なくなる。
    pub(crate) fn abandon(&mut self) {
        self.abandoned = true;
        self.bytes.clear();
        self.done = 0;
    }
}

impl Receiver for Channel {
    fn receive(&mut self, bytes: &[u8]) -> Written {
        self.push(bytes)
    }
}

impl Input for Channel {
    /// 届いていて読んでいないバイト。何も無く書く側が開いていれば、この呼び出しの中では届かないので失敗。
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        if self.is_starved() {
            return Err(StorageError::Failed);
        }
        Ok(self.bytes.get(self.done..).unwrap_or(&[]))
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        match (self.len(), self.closed, limit) {
            (1.., _, _) => Ok(Arrival::Bytes),
            (0, true, _) => Ok(Arrival::Ended),
            (0, false, Some(_)) => Ok(Arrival::Nothing),
            (0, false, None) => Err(StorageError::Failed),
        }
    }

    fn consume(&mut self, count: usize) {
        self.done = self.done.saturating_add(count).min(self.bytes.len());
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        crate::input::random(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_arrive_in_order_until_the_writer_closes() {
        let mut channel = Channel::default();
        assert_eq!(channel.wait(Some(Span::from_nanos(0))), Ok(Arrival::Nothing));
        assert!(channel.arrived().is_err());
        assert_eq!(channel.push(b"abc"), Written::All);
        assert_eq!(channel.arrived(), Ok(&b"abc"[..]));
        channel.consume(2);
        assert_eq!(channel.push(b"de"), Written::All);
        assert_eq!(channel.arrived(), Ok(&b"cde"[..]));
        channel.consume(3);
        channel.close();
        assert_eq!(channel.wait(None), Ok(Arrival::Ended));
        assert_eq!(channel.arrived(), Ok(&b""[..]));
    }

    #[test]
    fn writing_without_a_reader_is_unread() {
        let mut channel = Channel::default();
        channel.abandon();
        assert_eq!(channel.push(b"a"), Written::Unread);
    }
}
