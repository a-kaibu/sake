//! ImageGetDigestStream。
//!
//! Windows 実機 (guest/imagedigest.golden から imagedigest6.golden) で測った。呼ぶバイト列は [`super::plan`]。
//! ファイルの全体を読んでから、バイト列を一つずつゲストのヒープに置いて関数を呼ぶ。ファイルの位置は動かさない。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winfiles::rework::{Act, Rework, Reworking};
use sake_winfiles::whole::Unread;

use super::{Refused, plan};
use crate::cases::ImagehlpCase;
use crate::opened::{INVALID, Purpose, opened, refused, settled};

/// 関数の触る所: 開いたファイルと、バイト列を置くヒープ。
pub trait Imaging: Reworking + Blocks {}

impl<T: Reworking + Blocks> Imaging for T {}

/// 頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// ファイルを読む。
    Read(Rework),
    /// バイト列を渡して関数を呼ぶ。
    Feed(Invoke),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// 読んだ中身。
    Read(Result<Vec<u8>, Unread>),
    /// 呼んだ関数の戻り値。
    Fed(u32),
}

impl Ask for Want {
    type Reply = Got;
}

/// 呼ぶ関数と、渡す DIGEST_HANDLE。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sink {
    function: Va,
    handle: Va,
}

/// 続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Progress {
    /// ファイルを読んでいる。
    Reading {
        /// 渡す先。
        sink: Sink,
        /// 含める物の指定。
        level: u32,
    },
    /// 関数を呼んでいる。
    Feeding {
        /// 渡す先。
        sink: Sink,
        /// 呼んでいるバイト列のブロック。
        block: u32,
        /// 残りのバイト列 (後ろから呼ぶ)。
        rest: Vec<Vec<u8>>,
        /// 最後まで並べられたか。
        complete: bool,
    },
}

/// 次のバイト列を呼ぶ。無ければ答える。
fn feed(state: &mut dyn Imaging, sink: Sink, mut rest: Vec<Vec<u8>>, complete: bool) -> Result<Step<Want, Progress>, Halt> {
    let Some(chunk) = rest.pop() else {
        return Ok(Step::Done(if complete { Answer::fail(WinError::SUCCESS, 1) } else { INVALID }));
    };
    let length = u32::try_from(chunk.len()).map_err(|_| refused(ImagehlpCase::HugeCertificateFile))?;
    let block = state.take(length, false)?.ok_or(refused(ImagehlpCase::DigestHeapExhausted))?;
    let process = state.process();
    Guest::new(state, process).write(Va::new(block), &chunk)?;
    let args = vec![Argument::Value(sink.handle.get()), Argument::Value(block), Argument::Value(length)];
    Ok(Step::Ask(Want::Feed(Invoke { target: sink.function.get(), args }), Progress::Feeding { sink, block, rest, complete }))
}

/// `ImageGetDigestStream(ファイル, 指定, 関数, DIGEST_HANDLE)`。関数が 0 を返せば ERROR_OPERATION_ABORTED でやめる。
#[derive(Clone, Copy, Debug)]
pub struct DigestStream;

impl Operation for DigestStream {
    type State<'a> = &'a mut dyn Imaging;
    type Args = (Handle, Flags, Va, Va);
    type Ask = Want;
    type Next = Progress;

    fn start(state: Self::State<'_>, (file, level, function, handle): Self::Args) -> Result<Step<Want, Progress>, Halt> {
        if function.get() == 0 {
            return Ok(Step::Done(INVALID));
        }
        let Some(file) = opened(state, file, Purpose::Reads)? else { return Ok(Step::Done(INVALID)) };
        Ok(Step::Ask(Want::Read(Rework { file, act: Act::Read }), Progress::Reading { sink: Sink { function, handle }, level: level.0 }))
    }

    fn resume(state: Self::State<'_>, next: Progress, got: Got) -> Result<Step<Want, Progress>, Halt> {
        match (next, got) {
            (Progress::Reading { sink, level }, Got::Read(read)) => {
                let bytes = match settled(read)? {
                    Ok(bytes) => bytes,
                    Err(answer) => return Ok(Step::Done(answer)),
                };
                let planned = match plan(&bytes, level) {
                    Ok(planned) => planned,
                    Err(Refused::Image) => return Ok(Step::Done(INVALID)),
                    Err(Refused::Wraps) => return Err(refused(ImagehlpCase::DigestWraps)),
                    Err(Refused::Overlapped) => return Err(refused(ImagehlpCase::DigestOverlapped)),
                };
                let mut rest = planned.chunks;
                rest.reverse();
                feed(state, sink, rest, planned.complete)
            }
            (Progress::Feeding { sink, block, rest, complete }, Got::Fed(kept)) => {
                if !state.give(block)? {
                    return Err(Halt::Broken(Broken::State("署名の対象のブロックが放されている")));
                }
                if kept == 0 {
                    return Ok(Step::Done(Answer::fail(WinError::OPERATION_ABORTED, 0)));
                }
                feed(state, sink, rest, complete)
            }
            (Progress::Reading { .. }, Got::Fed(_)) | (Progress::Feeding { .. }, Got::Read(_)) => Err(Halt::Broken(Broken::State("署名の対象の続きに、別の頼みの答えが届いた"))),
        }
    }
}
