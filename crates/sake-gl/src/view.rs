//! 処理の関数の借りる状態。今の文脈が無ければ関数は何もせず、誤りは文脈に残る。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::context::Context;
use crate::error::GlError;
use crate::memory::{Batch, Places};
use crate::shared::Shared;

mod issue;
#[cfg(test)]
pub(crate) mod testing;

/// 今の文脈と、ゲストのメモリ。
pub struct View<'a> {
    /// 今の文脈と、組で共にするもの。
    pub current: Option<(&'a mut Context, &'a mut Shared)>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl View<'_> {
    /// `act` を行う。誤りは文脈に残して `None`。
    pub(crate) fn ask<T>(&mut self, act: impl FnOnce(&mut Context, &mut Shared) -> Result<T, GlError>) -> Option<T> {
        let (context, shared) = self.current.as_mut()?;
        context.restore_color();
        match act(context, shared) {
            Ok(done) => Some(done),
            Err(error) => {
                context.record(error);
                None
            }
        }
    }

    /// glBegin と glEnd の外で `act` を行う。誤りは文脈に残して `None`。
    pub(crate) fn act<T>(&mut self, act: impl FnOnce(&mut Context, &mut Shared) -> Result<T, GlError>) -> Option<T> {
        self.ask(|context, shared| context.outside().and_then(|()| act(context, shared)))
    }

    /// 番地 `from` の名前を `count` 個読む。負の数は GL_INVALID_VALUE。
    pub(crate) fn names(&mut self, count: i32, from: Va) -> Result<Option<Vec<u32>>, Halt> {
        let Some(count) = self.act(|_, _| u32::try_from(count).map_err(|_| GlError::InvalidValue)) else { return Ok(None) };
        let mut names = Vec::new();
        for at in (from.get()..).step_by(4).take(crate::number::index(count)) {
            names.push(u32::from_le_bytes(self.guest.read::<4>(Va::new(at))?));
        }
        Ok(Some(names))
    }

    /// 番地 `at` の語の並びの `batch` の分。
    pub(crate) fn words(&mut self, at: Va, Batch { start, count }: Batch) -> Result<Vec<u32>, Halt> {
        let places = Places::words(at.get());
        let mut bytes = vec![0; crate::number::index(places.length(count))];
        self.guest.read_into(Va::new(places.at(start)), &mut bytes)?;
        Ok(bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect())
    }

    /// `bytes` を番地 `start` へ書く。触れられなければ、その手前の `group` バイトの組の分だけを書いて止まる。
    pub(crate) fn put_whole(&mut self, start: Va, bytes: &[u8], group: u32) -> Result<(), Halt> {
        let written = self.guest.write(start, bytes);
        if let Err(Halt::Fault(fault)) = written {
            let places = Places { start: start.get(), stride: group };
            let reached = bytes.get(..crate::number::index(places.before(fault.addr))).absent(Absent::PastEnd, &[]);
            self.guest.write(start, reached)?;
        }
        written
    }

    /// 答えがあれば番地 `out` へ書く。
    pub(crate) fn put(&mut self, out: Va, bytes: Option<Vec<u8>>) -> Result<Answer, Halt> {
        if let Some(bytes) = bytes {
            self.guest.write(out, &bytes)?;
        }
        Ok(Answer::new(0))
    }
}
