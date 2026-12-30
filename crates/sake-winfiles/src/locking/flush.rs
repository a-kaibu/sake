//! FlushFileBuffers。書いた中身は WriteFile が終わる前に記憶域へ渡っているので、ファイルには書き出すものは残っていない。
//! パイプの書く端は、書いたものが全て読まれるまで待つ。標準出力はホストがすぐに受け取る。

use sake_core::end::Broken;
use sake_host::FoldedPath;
use sake_kernel32_core::error::WinError;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::pipe::calls::{self, Calls, Stepped};
use sake_kernel32_core::word::{FALSE, TRUE};
use sake_winapi::args::Handle;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Wait, Woken};

use super::{Lockable, Locking, lockable};


/// FlushFileBuffers の触る状態。
pub trait Flushing: Locking + Calls<FoldedPath> {}

impl<S: Locking + Calls<FoldedPath> + ?Sized> Flushing for S {}

/// FlushFileBuffers の、待たない相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flushes {
    /// 書けるファイルか、ホストがすぐに受け取る標準出力。
    Written,
    /// 書けないファイル。
    ReadOnly,
    /// NUL の装置。
    Null,
}

/// 断るエラー。
const fn refusal(flushes: Flushes) -> Option<WinError> {
    match flushes {
        Flushes::Written => None,
        Flushes::ReadOnly => Some(WinError::ACCESS_DENIED),
        Flushes::Null => Some(WinError::INVALID_FUNCTION),
    }
}

/// `FlushFileBuffers(hFile)`: 書けるファイルと標準出力なら最後のエラーを変えずに TRUE、パイプの書く端は全て読まれるまで
/// 待つ。書けないファイルとパイプの読む端は ERROR_ACCESS_DENIED、NUL は ERROR_INVALID_FUNCTION、他は
/// ERROR_INVALID_HANDLE で FALSE。
pub struct FlushFileBuffers;

impl Operation for FlushFileBuffers {
    type Args = (Handle,);
    type State<'a> = &'a mut dyn Flushing;
    type Ask = Wait;
    type Next = calls::Waiting;

    fn start(state: Self::State<'_>, (handle,): (Handle,)) -> Stepped {
        let flushes = match state.object(handle.0) {
            Some(Object::Pipe(end)) => return calls::transfer::flush(state, end),
            Some(Object::ConsoleOutput(_)) => Flushes::Written,
            _ => match lockable(state, handle.0)? {
                Lockable::File(key) => {
                    let file = state.files().get(key).ok_or(Halt::Broken(Broken::State("ハンドルの指すファイルが無い")))?;
                    if file.writable() { Flushes::Written } else { Flushes::ReadOnly }
                }
                Lockable::Null => Flushes::Null,
                Lockable::Refused(error) => return Ok(Step::Done(Answer::fail(error, FALSE))),
            },
        };
        Ok(Step::Done(match refusal(flushes) {
            Some(error) => Answer::fail(error, FALSE),
            None => Answer::new(TRUE),
        }))
    }

    fn resume(state: Self::State<'_>, next: calls::Waiting, woken: Woken) -> Stepped {
        calls::resume(state, next, woken)
    }
}
