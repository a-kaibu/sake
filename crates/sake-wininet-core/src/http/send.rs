//! `HttpSendRequest`・`InternetReadFile`・`InternetQueryDataAvailable`・`InternetCloseHandle`。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。通信は通信の表の上だけで行い、表を変えた後は鈴を鳴らすように頼み ([`NetAsk::Ring`])、
//! 進めなければ表が変わるのを待つように頼む ([`NetAsk::Wait`])。続きは要求のハンドルと引数だけで、進み具合は [`Exchanges`] が持つ。

mod open_url;
mod request;

pub use open_url::{Opening, OpenUrlA, OpenUrlW};

use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::cache::Cache;
use super::strings::{Kind, put};
use super::transfer::{Exchanges, Goal, Line, Pumped};
use crate::auth::Vault;
use crate::cookie::Jar;
use request::Verdict;
use super::{Entry, FALSE, Hinternet, Node, TRUE, Wire, case, done, refuse};
use crate::WininetCase;

/// 通信の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetAsk {
    /// 通信の表を変えたので、待っている全てのスレッドを起こす。
    Ring,
    /// 通信の表が変わるか、期限 (ナノ秒) まで待つ。
    Wait(Option<u64>),
}

impl Ask for NetAsk {
    type Reply = ();
}

/// 通信する関数が借りる状態。
pub struct Sending<'a> {
    /// ハンドルとメモリ。
    pub wire: Wire<'a>,
    /// 要求の接続。
    pub exchanges: &'a mut Exchanges,
    /// 通信の表。
    pub line: Line<'a>,
    /// Cookie の保管庫。
    pub jar: &'a mut Jar,
    /// 認証の覚え。
    pub vault: &'a mut Vault,
    /// URL キャッシュ。
    pub cache: &'a mut Cache,
    /// 今 (FILETIME)。
    pub wall: u64,
}

impl Sending<'_> {
    /// 同じ状態の短い借り。
    fn reborrow(&mut self) -> Sending<'_> {
        Sending {
            wire: Wire { guest: self.wire.guest.reborrow(), handles: self.wire.handles },
            exchanges: self.exchanges,
            line: Line { net: self.line.net, process: self.line.process, now: self.line.now, changed: self.line.changed },
            jar: self.jar,
            vault: self.vault,
            cache: self.cache,
            wall: self.wall,
        }
    }
}

/// 要求の接続を進めて、頼みか答えにする。答えは表を変えていないときだけ出す。
fn driven<N>(state: &mut Sending<'_>, request: u32, goal: Goal, next: N) -> Result<Result<Pumped, Step<NetAsk, N>>, Halt> {
    let pumped = state.exchanges.pump(&mut state.line, request, goal).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
    let pumped = pumped.map_err(|_| case(WininetCase::UnmeasuredResponse))?;
    Ok(match pumped {
        _ if state.line.changed => Err(Step::Ask(NetAsk::Ring, next)),
        Pumped::Blocked(deadline) => Err(Step::Ask(NetAsk::Wait(deadline), next)),
        pumped @ (Pumped::Done | Pumped::Failed(_)) => Ok(pumped),
    })
}

/// `HttpSendRequest(要求, ヘッダー, ヘッダーの長さ, 本文, 本文の長さ)`。
pub struct SendRequestA;

/// [`SendRequestA`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Sent {
    request: u32,
    /// たどった回数。
    hops: u32,
    /// 利用者と合言葉を付けて送り直した回数。
    answers: u32,
    /// 返事の本文を読み切った後にすること (返事の見出しを待つ間は `None`)。
    after: Option<After>,
    /// 送り直すときに読み直す本文の番地。
    body: Va,
    /// 本文の長さ。
    length: u32,
}

impl Sent {
    /// 送り始めた要求の続き。
    const fn first(request: u32, body: Va, length: u32) -> Self {
        Self { request, hops: 0, answers: 0, after: None, body, length }
    }
}

/// 返事の本文を読み切った後にすること。
#[derive(Clone, Copy, Debug, Save)]
enum After {
    /// 移った先へ送る。
    Follow,
    /// 利用者と合言葉を付けて同じ要求を送る。
    Answer,
    /// 失敗で返す。
    Fail(WinError),
}

/// 一回の呼び出しで認証に答える回数の上限。これより多く問い直す相手は測っていない。
const MOST_ANSWERS: u32 = 8;

impl Operation for SendRequestA {
    type Args = (Hinternet, Va, Number, Va, Number);
    type State<'a> = Sending<'a>;
    type Ask = NetAsk;
    type Next = Sent;

    fn start(mut state: Sending<'_>, args: Self::Args) -> Result<Step<NetAsk, Sent>, Halt> {
        let (request, _, _, body, length) = args;
        if let Some(error) = request::begin(&mut state, args, Kind::Ansi)? {
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        Self::resume(state, Sent::first(request.0, body, length.0), ())
    }

    fn resume(mut state: Sending<'_>, mut next: Sent, (): ()) -> Result<Step<NetAsk, Sent>, Halt> {
        loop {
            let goal = if next.after.is_some() { Goal::Body(usize::MAX) } else { Goal::Head };
            match driven(&mut state, next.request, goal, next)? {
                Err(step) => return Ok(step),
                Ok(Pumped::Failed(error)) => return Ok(Step::Done(Answer::fail(error, FALSE))),
                Ok(_) => match next.after {
                    Some(After::Fail(error)) => {
                        state.exchanges.drop_flight(&mut state.line, next.request);
                        return Ok(Step::Done(Answer::fail(error, FALSE)));
                    }
                    Some(After::Follow) => {
                        if let Some(error) = request::follow(&mut state, next.request)? {
                            return Ok(Step::Done(Answer::fail(error, FALSE)));
                        }
                        next = Sent { after: None, ..next };
                    }
                    Some(After::Answer) => {
                        if let Some(error) = request::again(&mut state, next.request, next.body, next.length)? {
                            return Ok(Step::Done(Answer::fail(error, FALSE)));
                        }
                        next = Sent { after: None, ..next };
                    }
                    None => match request::received(&mut state, next.request, next.hops, next.answers == 0)? {
                        Verdict::Respond => return Ok(Step::Done(done())),
                        Verdict::Follow => next = Sent { hops: next.hops.saturating_add(1), after: Some(After::Follow), ..next },
                        Verdict::Fail(error) => next = Sent { after: Some(After::Fail(error)), ..next },
                        Verdict::Answer if next.answers >= MOST_ANSWERS => return Err(case(WininetCase::Authentication)),
                        Verdict::Answer => next = Sent { answers: next.answers.saturating_add(1), after: Some(After::Answer), ..next },
                    },
                },
            }
        }
    }
}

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
    request: u32,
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
    request: u32,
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

/// `InternetCloseHandle(ハンドル)`。
pub struct CloseHandle;

/// [`CloseHandle`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Closed;

impl Operation for CloseHandle {
    type Args = (Hinternet,);
    type State<'a> = Sending<'a>;
    type Ask = NetAsk;
    type Next = Closed;

    /// # 契約
    /// - 後: ハンドルとそこから作ったハンドルを閉じ、その接続を閉じて TRUE。NULL か知らないハンドルは FALSE と ERROR_INVALID_HANDLE @test(closing_drops_the_connections) @test(sake::guests wininethandles::the_default_host_matches_windows)
    fn start(mut state: Sending<'_>, (handle,): (Hinternet,)) -> Result<Step<NetAsk, Closed>, Halt> {
        let root = state.wire.handles.closing(handle.0);
        let Some(gone) = state.wire.handles.close(root) else { return Ok(Step::Done(refuse(WinError::INVALID_HANDLE))) };
        for handle in gone {
            state.exchanges.drop_flight(&mut state.line, handle);
            state.exchanges.drop_session(&mut state.line, handle);
        }
        if state.line.changed { Ok(Step::Ask(NetAsk::Ring, Closed)) } else { Ok(Step::Done(done())) }
    }

    fn resume(_: Sending<'_>, _: Closed, (): ()) -> Result<Step<NetAsk, Closed>, Halt> {
        Ok(Step::Done(done()))
    }
}
