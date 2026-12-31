//! `InternetOpenUrl`。URL の相手への接続と GET の要求を作り、`HttpSendRequest` と同じに送る。
//!
//! Windows 実機で測った (docs/measured/wininet.md)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::strings::{Kind, read};
use super::super::url::canonical_path;
use super::super::{Entry, FALSE, Hinternet, Node, case};
use super::{NetAsk, SendRequestA, Sending, Sent, request};
use crate::WininetCase;
use crate::auth::{Credentials, Login};
use crate::crack::Mode;
use crate::http::status::Event;
use crate::crack::parse::{Cracked, Piece, Refusal, crack};

/// INTERNET_FLAG_SECURE。
const SECURE: u32 = 0x0080_0000;
/// INTERNET_SCHEME_FTP・HTTP・HTTPS・FILE。
const FTP: i32 = 1;
const HTTP: i32 = 3;
const HTTPS: i32 = 4;
const FILE: i32 = 5;

/// `InternetOpenUrl(親, URL, ヘッダー, ヘッダーの長さ, フラグ, 呼び出し側の値)`。
type Args = (Hinternet, Va, Va, Number, Flags, SizeT);

/// `InternetOpenUrl`。`WIDE` は URL とヘッダーが UTF-16 か。
pub struct OpenUrl<const WIDE: bool>;

/// `InternetOpenUrlA`。
pub type OpenUrlA = OpenUrl<false>;

/// `InternetOpenUrlW`。
pub type OpenUrlW = OpenUrl<true>;

/// [`OpenUrl`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Opening {
    /// 返事を待っている。
    Sending(Sent),
    /// 閉じた接続をほかのスレッドに知らせたら、失敗を返す。
    Failed(WinError),
}

/// URL の行き先。
struct Destination {
    host: Vec<u8>,
    port: u16,
    user: Vec<u8>,
    password: Vec<u8>,
    /// 問い合わせと `#` から後ろも含む道。
    path: Vec<u8>,
    secure: bool,
}

/// URL を行き先に分ける。断るなら最後のエラー。
fn destination(url: &[u8]) -> Result<Result<Destination, WinError>, Halt> {
    // 末尾の空白は除き、先頭の空白はスキームの名前に含まれる
    let end = url.iter().rposition(|&byte| byte != b' ').map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
    let url = url.get(..end).absent_default(Absent::PastEnd);
    if url.is_empty() {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    let parsed = crack(url, Mode::Plain, false);
    let cracked: Cracked = match parsed.parts {
        Ok(cracked) => cracked,
        Err(Refusal::Invalid) => return Ok(Err(WinError::code::<12005>())),
        Err(Refusal::Unrecognized) => return Ok(Err(WinError::code::<12006>())),
    };
    match cracked.scheme_id {
        HTTP | HTTPS => {}
        FTP | FILE => return Err(case(WininetCase::FileTransferUrl)),
        _ => return Ok(Err(WinError::code::<12006>())),
    }
    let piece = |piece: Option<Piece>| piece.and_then(|piece| parsed.work.get(piece.at..piece.at.saturating_add(piece.len))).absent_default(Absent::Omitted).to_vec();
    let path = canonical_path(&piece(Some(cracked.path))).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    Ok(Ok(Destination { host: piece(cracked.host), port: cracked.port, user: piece(cracked.user), password: piece(cracked.pass), path, secure: cracked.scheme_id == HTTPS }))
}

/// 接続と要求のハンドルを作る。断るなら最後のエラー。
fn opened(state: &mut Sending<'_>, (net, url, _, _, flags, context): Args, strings: Kind) -> Result<Result<u32, WinError>, Halt> {
    let timeouts = match state.wire.handles.get(net.0) {
        None => return Ok(Err(WinError::INVALID_HANDLE)),
        Some(Entry { node: Node::Internet { .. }, timeouts, .. }) => *timeouts,
        Some(_) => return Ok(Err(WinError::code::<12018>())),
    };
    let url = read(&mut state.wire.guest, url, strings)?.absent_default(Absent::Omitted);
    let Destination { host, port, user, password, path, secure } = match destination(&url)? {
        Ok(destination) => destination,
        Err(error) => return Ok(Err(error)),
    };
    let node = Node::Connect { host, port, login: Login::given(Credentials { user, password }), owned: true };
    let connection = state.wire.handles.insert(Entry { parent: net.0, timeouts, context: context.0, node })?;
    let node = Node::Request {
        verb: b"GET".to_vec(), path, secure: secure || flags.0 & SECURE != 0, headers: Vec::new(), flags: flags.0,
        security: super::super::security::Mask::default(), sent: None, response: None, moved: None, login: Login::default(), auth: Box::default(), report: None, revalidating: false,
    };
    let request = state.wire.handles.insert(Entry { parent: connection, timeouts, context: context.0, node })?;
    // 作った接続は知らせず、InternetOpen のハンドルに要求を知らせる
    state.wire.handles.created(connection, request);
    Ok(Ok(request))
}

/// 要求 `request` と接続を閉じて、`error` で失敗する。`completing` (裏のスレッドが進めている) なら、閉じる前に完了を知らせる。
fn failed(mut state: Sending<'_>, request: u32, error: WinError, completing: bool) -> Step<NetAsk, Opening> {
    if completing {
        state.wire.handles.tell(request, Event::Completed { result: FALSE, error: error.number() });
    }
    let root = state.wire.handles.closing(request);
    for handle in state.wire.handles.close(root).absent_default(Absent::NotFound) {
        state.exchanges.drop_flight(&mut state.line, handle);
        state.exchanges.drop_session(&mut state.line, handle);
    }
    if state.line.changed { Step::Ask(NetAsk::Ring, Opening::Failed(error)) } else { Step::Done(Answer::fail(error, FALSE)) }
}

/// 送受信を進めた結果を、`InternetOpenUrl` の答えにする。
fn answered(state: Sending<'_>, step: Step<NetAsk, Sent>, request: u32, completing: bool) -> Step<NetAsk, Opening> {
    match step {
        Step::Ask(ask, next) => Step::Ask(ask, Opening::Sending(next)),
        Step::Done(answer) if answer.value == FALSE => failed(state, request, answer.error.absent(Absent::Unset, WinError::SUCCESS), completing),
        Step::Done(_) => Step::Done(Answer::fail(WinError::SUCCESS, request)),
    }
}

fn start(mut state: Sending<'_>, args: Args, strings: Kind) -> Result<Step<NetAsk, Opening>, Halt> {
    let request = match opened(&mut state, args, strings)? {
        Ok(request) => request,
        Err(error) => return Ok(Step::Done(Answer::fail(error, FALSE))),
    };
    let (_, _, headers, headers_length, _, _) = args;
    if let Some(error) = request::begin(&mut state, (Hinternet(request), headers, headers_length, Va::new(0), Number(0)), strings)? {
        return Ok(failed(state, request, error, false));
    }
    resume(state, Opening::Sending(Sent::first(request, Va::new(0), 0)), false)
}

fn resume(mut state: Sending<'_>, next: Opening, deferred: bool) -> Result<Step<NetAsk, Opening>, Halt> {
    let sent = match next {
        Opening::Failed(error) => return Ok(Step::Done(Answer::fail(error, FALSE))),
        Opening::Sending(sent) => sent,
    };
    let request = sent.request;
    let step = SendRequestA::resume(state.reborrow(), sent, ())?;
    let completing = deferred && state.wire.handles.asynchronous(request);
    Ok(answered(state, step, request, completing))
}

impl<const WIDE: bool> Operation for OpenUrl<WIDE> {
    type Args = Args;
    type State<'a> = Sending<'a>;
    type Ask = NetAsk;
    type Next = Opening;

    fn start(state: Sending<'_>, args: Args) -> Result<Step<NetAsk, Opening>, Halt> {
        start(state, args, if WIDE { Kind::Wide } else { Kind::Ansi })
    }

    fn resume(state: Sending<'_>, next: Opening, (): ()) -> Result<Step<NetAsk, Opening>, Halt> {
        resume(state, next, true)
    }
}
