//! `CreateDIBPatternBrush`: 詰めた DIB を持つメモリを `GlobalLock` して読み、`GlobalUnlock` してから返す (guest/bmpmake.golden)。
//! 最後のエラーの変わり方は `GlobalUnlock` のもの (鍵が残らなければ 0、残れば変わらない)。固定と解除は、頼み ([`Global`]) を運ぶ側。

use sake_save::Save;
use sake_winapi::args::{Hglobal, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calls::{Brushing, packed_brush};

/// 動かせるメモリの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Global {
    /// `GlobalLock`。答えは中身の番地。
    Lock(u32),
    /// `GlobalUnlock`。答えは使わない。
    Unlock(u32),
}

impl Ask for Global {
    type Reply = u32;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 固定したので、使い方 `usage` で読んでブラシを作る。
    Read {
        /// メモリのハンドル。
        handle: u32,
        /// 色の表の使い方。
        usage: u32,
    },
    /// 放したので、作ったブラシのハンドル (作れなければ 0) を返す。
    Return(u32),
}

/// `CreateDIBPatternBrush`。NULL のハンドルは固定せずに NULL。
#[derive(Debug)]
pub struct CreateDibPatternBrush;

impl Operation for CreateDibPatternBrush {
    type Args = (Hglobal, Number);
    type State<'a> = Brushing<'a>;
    type Ask = Global;
    type Next = Next;

    fn start(_: Brushing<'_>, (memory, usage): (Hglobal, Number)) -> Result<Step<Global, Next>, Halt> {
        if memory.0 == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        Ok(Step::Ask(Global::Lock(memory.0), Next::Read { handle: memory.0, usage: usage.0 }))
    }

    fn resume(state: Brushing<'_>, next: Next, at: u32) -> Result<Step<Global, Next>, Halt> {
        Ok(match next {
            Next::Read { handle, usage } => {
                let made = packed_brush(state, (Va::new(at), Number(usage)))?;
                Step::Ask(Global::Unlock(handle), Next::Return(made.value))
            }
            Next::Return(brush) => Step::Done(Answer::new(brush)),
        })
    }
}
