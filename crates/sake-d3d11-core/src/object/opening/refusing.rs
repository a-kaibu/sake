//! 装置を作らずに返す答え。

use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Opened, Outs};
use crate::object::chain::spec::Flaw;
use crate::object::watching::Watching;

/// 渡した出力先の全てに 0 を書いて `answer`。
pub(super) fn refused(mut state: Watching<'_>, outs: Outs, answer: Answer) -> Opened {
    for out in [outs.device, outs.level, outs.context, outs.chain] {
        if out != 0 {
            state.guest.write(Va::new(out), &0u32.to_le_bytes())?;
        }
    }
    Ok(Step::Done(answer))
}

/// 鎖の説明の誤りで、装置を作らずに返す答え。最後のエラーは装置を作った後の 0 (作りかけの鎖は ERROR_FILE_NOT_FOUND)。
pub(super) fn flawed(state: Watching<'_>, outs: Outs, flaw: Flaw) -> Opened {
    match flaw {
        Flaw::Unmeasured(case) => Err(Halt::Refused(case.into())),
        Flaw::Early(code) => refused(state, outs, Answer::fail(WinError::SUCCESS, code)),
        Flaw::Late(code) => refused(state, outs, Answer::fail(WinError::FILE_NOT_FOUND, code)),
    }
}
