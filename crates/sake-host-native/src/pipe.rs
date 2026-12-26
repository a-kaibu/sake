//! 二つの実行の間のパイプ: 書いた順のバイトと、両側が閉じたか。

use sake::host::Written;

/// パイプ。書く側は [`Pipe::push`]、読む側は [`Pipe::pending`] と [`Pipe::consume`]。
#[derive(Debug, Default)]
pub struct Pipe {
    bytes: Vec<u8>,
    /// `bytes` の中で読み終えた長さ。
    done: usize,
    /// 書く側が閉じた。
    closed: bool,
    /// 読む側が居なくなった。
    abandoned: bool,
}

impl Pipe {
    /// 届いていて読んでいないバイト (待たない)。
    #[must_use]
    pub fn pending(&self) -> &[u8] {
        self.bytes.get(self.done..).unwrap_or(&[])
    }

    /// 書く側が閉じたか。
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    /// 読み終えた分を進める。
    pub fn consume(&mut self, count: usize) {
        self.done = self.done.saturating_add(count).min(self.bytes.len());
    }

    /// 読んでいない長さ。
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len().saturating_sub(self.done)
    }

    /// 読んでいないバイトが無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 読む側が待つしかないか (何も無く、書く側も開いている)。
    #[must_use]
    pub const fn is_starved(&self) -> bool {
        self.is_empty() && !self.closed
    }

    /// 後ろへ書く。読む側が居なければ [`Written::Unread`]。
    pub fn push(&mut self, data: &[u8]) -> Written {
        if self.abandoned {
            return Written::Unread;
        }
        self.bytes.drain(..self.done.min(self.bytes.len()));
        self.done = 0;
        self.bytes.extend_from_slice(data);
        Written::All
    }

    /// 書く側を閉じる。
    pub const fn close(&mut self) {
        self.closed = true;
    }

    /// 読む側が居なくなる。
    pub fn abandon(&mut self) {
        self.abandoned = true;
        self.bytes.clear();
        self.done = 0;
    }
}

#[cfg(test)]
mod tests {
    use sake::host::Written;

    use super::Pipe;

    #[test]
    fn bytes_are_read_in_order_until_the_writer_closes() {
        let mut pipe = Pipe::default();
        assert!(pipe.is_empty() && pipe.is_starved());
        assert_eq!(pipe.push(b"abc"), Written::All);
        pipe.consume(2);
        assert_eq!(pipe.push(b"de"), Written::All);
        assert_eq!(pipe.pending(), b"cde");
        pipe.consume(3);
        pipe.close();
        assert!(pipe.is_closed() && !pipe.is_starved());
    }

    #[test]
    fn writing_without_a_reader_is_unread() {
        let mut pipe = Pipe::default();
        pipe.abandon();
        assert_eq!(pipe.push(b"a"), Written::Unread);
    }
}
