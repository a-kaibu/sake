//! 段の入力と、そこから待たずに取り出す方法。

use sake::host::StorageError;
use sake_mac::input::{Arrival, Input, Span};

use super::super::channel::Reading;
use crate::input::StandardInput;

/// 段の入力: 一つ目の段は外の標準入力、他は前の段のパイプ。
pub(in super::super) enum Source<'a> {
    /// このコマンドの標準入力。
    Outer(&'a mut StandardInput),
    /// 前の段の出力。
    Pipe(Reading<'a>),
}

/// 待たずに取り出した入力。
pub(in super::super) enum Taken {
    Bytes(Vec<u8>),
    Nothing,
    Ended,
}

impl Source<'_> {
    /// 届いている分を、待たずに取り出す。
    pub(in super::super) fn take(&mut self) -> Result<Taken, StorageError> {
        match self {
            Source::Outer(input) => match input.wait(Some(Span::from_nanos(0)))? {
                Arrival::Nothing => Ok(Taken::Nothing),
                Arrival::Ended => Ok(Taken::Ended),
                Arrival::Bytes => {
                    let bytes = input.arrived()?.to_vec();
                    input.consume(bytes.len());
                    Ok(Taken::Bytes(bytes))
                }
            },
            Source::Pipe(Reading(pipe)) => {
                let bytes = pipe.pending().to_vec();
                pipe.consume(bytes.len());
                Ok(match (bytes.is_empty(), pipe.is_closed()) {
                    (false, _) => Taken::Bytes(bytes),
                    (true, true) => Taken::Ended,
                    (true, false) => Taken::Nothing,
                })
            }
        }
    }

    /// 読む者が居なくなった。
    pub(super) fn abandon(&mut self) {
        if let Source::Pipe(Reading(pipe)) = self {
            pipe.abandon();
        }
    }
}

impl Input for Source<'_> {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        match self {
            Source::Outer(input) => input.arrived(),
            Source::Pipe(channel) => channel.arrived(),
        }
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        match self {
            Source::Outer(input) => input.wait(limit),
            Source::Pipe(channel) => channel.wait(limit),
        }
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        match self {
            Source::Outer(input) => input.closed(),
            Source::Pipe(channel) => channel.closed(),
        }
    }

    fn consume(&mut self, count: usize) {
        match self {
            Source::Outer(input) => input.consume(count),
            Source::Pipe(channel) => channel.consume(count),
        }
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        crate::input::random(out)
    }
}
