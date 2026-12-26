//! パイプの読む側を、実行の入力 ([`Input`]) にする。

use sake::host::StorageError;
use sake_host_native::Pipe;
use sake_mac::input::{Arrival, Input, Span};

/// パイプの読む側。
pub(crate) struct Reading<'a>(pub(crate) &'a mut Pipe);

impl Input for Reading<'_> {
    /// 届いていて読んでいないバイト。何も無く書く側が開いていれば、この呼び出しの中では届かないので失敗。
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        if self.0.is_starved() {
            return Err(StorageError::Failed);
        }
        Ok(self.0.pending())
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        match (self.0.len(), self.0.is_closed(), limit) {
            (1.., _, _) => Ok(Arrival::Bytes),
            (0, true, _) => Ok(Arrival::Ended),
            (0, false, Some(_)) => Ok(Arrival::Nothing),
            (0, false, None) => Err(StorageError::Failed),
        }
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(self.0.is_closed())
    }

    fn consume(&mut self, count: usize) {
        self.0.consume(count);
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        crate::input::random(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_waits_until_the_writer_closes() {
        let mut pipe = Pipe::default();
        assert_eq!(Reading(&mut pipe).wait(Some(Span::from_nanos(0))), Ok(Arrival::Nothing));
        assert!(Reading(&mut pipe).arrived().is_err());
        pipe.close();
        assert_eq!(Reading(&mut pipe).wait(None), Ok(Arrival::Ended));
        assert_eq!(Reading(&mut pipe).arrived(), Ok(&b""[..]));
    }
}
