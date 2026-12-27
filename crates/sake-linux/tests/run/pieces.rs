//! 小分けに届く入力。

use sake_core::host::StorageError;
use sake_linux::input::{Arrival, Input, Span};

/// 小分けに届き、`fails` なら最後に失敗する入力。
pub(crate) struct Pieces {
    pub(crate) left: Vec<Vec<u8>>,
    pub(crate) fails: bool,
}

impl Input for Pieces {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        match self.left.first() {
            None if self.fails => Err(StorageError::AccessDenied),
            None => Ok(&[]),
            Some(piece) => Ok(piece),
        }
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        // 空の塊は、まだ届いていないこと。
        Ok(match self.left.first() {
            None => Arrival::Ended,
            Some(piece) if !piece.is_empty() => Arrival::Bytes,
            Some(_) => {
                self.left.remove(0);
                if limit.is_some() { Arrival::Nothing } else { self.wait(limit)? }
            }
        })
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(self.left.len() <= 1)
    }

    fn consume(&mut self, count: usize) {
        if let Some(piece) = self.left.first_mut() {
            piece.drain(..count);
            if piece.is_empty() {
                self.left.remove(0);
            }
        }
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        out.fill(1);
        Ok(())
    }
}
