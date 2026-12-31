//! `InternetReadFile` と `InternetQueryDataAvailable`。本文の終わりを読んだ返事は、ここで URL キャッシュに入る。

use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{NetAsk, Sending, driven};
use crate::WininetCase;
use crate::http::strings::put;
use crate::http::transfer::{Goal, Pumped};
use crate::http::{Entry, FALSE, Hinternet, Node, TRUE, case, done, refuse};

/// 要求のハンドルで、送った後でなければ、最後のエラー。
fn sent(state: &Sending<'_>, request: u32) -> Result<Option<WinError>, Halt> {
    match state.wire.handles.get(request) {
        None => Ok(Some(WinError::INVALID_HANDLE)),
        // 覚えだけを引いて無かった要求は、空の本文を返す
        Some(Entry { node: Node::Request { response: Some(_), .. } | Node::Request { report: Some(8), .. }, .. }) => Ok(None),
        Some(Entry { node: Node::Request { .. }, .. }) => Err(case(WininetCase::UnmeasuredSend)),
        Some(_) => Ok(Some(WinError::code::<12018>())),
    }
}

/// `InternetReadFile(要求, 入れ物, 大きさ, 読んだ数)`。
pub struct ReadFile;

/// [`ReadFile`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    pub(super) request: u32,
    buffer: Va,
    length: u32,
    count: Va,
}

impl Operation for ReadFile {
    type Args = (Hinternet, Va, Number, Va);
    type State<'a> = Sending<'a>;
    type Ask = NetAsk;
    type Next = Reading;

    fn start(mut state: Sending<'_>, (request, buffer, length, count): Self::Args) -> Result<Step<NetAsk, Reading>, Halt> {
        if count.get() == 0 {
            return Ok(Step::Done(refuse(WinError::INVALID_PARAMETER)));
        }
        // 要求でないハンドルでは数の置き場所に触らない
        if let Some(error) = sent(&state, request.0)? {
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        put(&mut state.wire.guest, count, &[0; 4])?;
        Self::resume(state, Reading { request: request.0, buffer, length: length.0, count }, ())
    }

    fn resume(mut state: Sending<'_>, next: Reading, (): ()) -> Result<Step<NetAsk, Reading>, Halt> {
        let length = sake_num::host_len(next.length);
        match driven(&mut state, next.request, Goal::Body(length), next)? {
            Err(step) => Ok(step),
            Ok(Pumped::Failed(error)) => Ok(Step::Done(Answer::fail(error, FALSE))),
            Ok(_) => {
                let flight = state.exchanges.flight(next.request).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
                let bytes = flight.take(length);
                // 終わりを読んだ返事を覚える
                if bytes.is_empty() && length > 0
                    && let Some(kept) = flight.kept()
                {
                    state.cache.keep(kept.url, kept.entry, kept.body);
                }
                state.wire.guest.write(next.buffer, &bytes)?;
                let count = sake_num::len32(bytes.len()).ok_or_else(|| case(WininetCase::LongText))?;
                put(&mut state.wire.guest, next.count, &count.to_le_bytes())?;
                Ok(Step::Done(done()))
            }
        }
    }
}

/// `InternetQueryDataAvailable(要求, 数, 旗, 呼び出し側の値)`。
pub struct QueryDataAvailable;

/// [`QueryDataAvailable`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Waiting {
    pub(super) request: u32,
    count: Va,
}

impl Operation for QueryDataAvailable {
    type Args = (Hinternet, Va, Flags, SizeT);
    type State<'a> = Sending<'a>;
    type Ask = NetAsk;
    type Next = Waiting;

    fn start(state: Sending<'_>, (request, count, _, _): Self::Args) -> Result<Step<NetAsk, Waiting>, Halt> {
        if let Some(error) = sent(&state, request.0)? {
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        Self::resume(state, Waiting { request: request.0, count }, ())
    }

    fn resume(mut state: Sending<'_>, next: Waiting, (): ()) -> Result<Step<NetAsk, Waiting>, Halt> {
        match driven(&mut state, next.request, Goal::Some, next)? {
            Err(step) => Ok(step),
            Ok(Pumped::Failed(error)) => Ok(Step::Done(Answer::fail(error, FALSE))),
            Ok(_) => {
                let flight = state.exchanges.flight(next.request).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
                let there = sake_num::len32(flight.response.available()).ok_or_else(|| case(WininetCase::LongText))?;
                // チャンクの返事の初めの問いだけは、最後のエラーを 0 にする。
                let first = !flight.asked && flight.response.chunked();
                flight.asked = true;
                if there == 0
                    && let Some(kept) = flight.kept()
                {
                    state.cache.keep(kept.url, kept.entry, kept.body);
                }
                if next.count.get() != 0 {
                    put(&mut state.wire.guest, next.count, &there.to_le_bytes())?;
                }
                Ok(Step::Done(if first { done() } else { Answer::new(TRUE) }))
            }
        }
    }
}
