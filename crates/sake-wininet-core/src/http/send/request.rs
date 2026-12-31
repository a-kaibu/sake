//! `HttpSendRequest` の要求の組み立てと、受け取った見出しの扱い。

mod cached;
mod present;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::super::compose::{Composed, Cookies, Leg, compose};
use super::super::headers::{ADD_IF_NEW, add_lines};
use super::super::security::Mask;
use super::super::redirect::{MOST_HOPS, Place, Reject, Server, Target, followed, moving, resolve};
use super::super::cache::Lookup;
use super::super::head::Head;
use super::super::response::Response;
use super::super::strings::{Kind, read, read_counted};
use super::super::transfer::{Destination, Journey};
use super::super::{Entry, Header, Hinternet, Node, case};
use super::Sending;
use crate::WininetCase;
use crate::auth::{Auth, Authority};
use crate::cookie::Caller;
use crate::cookie::line::parse;
use crate::cookie::site::{Site, directory};

/// INTERNET_FLAG_RELOAD。
const RELOAD: u32 = 0x8000_0000;
/// INTERNET_FLAG_NO_CACHE_WRITE。
const NO_CACHE_WRITE: u32 = 0x0400_0000;
/// INTERNET_FLAG_KEEP_CONNECTION。
const KEEP_CONNECTION: u32 = 0x0040_0000;
/// INTERNET_FLAG_NO_COOKIES。
const NO_COOKIES: u32 = 0x0008_0000;
/// INTERNET_FLAG_NO_AUTH。
const NO_AUTH: u32 = 0x0004_0000;
/// INTERNET_FLAG_NO_AUTO_REDIRECT。
const NO_AUTO_REDIRECT: u32 = 0x0020_0000;
/// 長さを渡さない (0 で終わる文字列)。
const UNTERMINATED: u32 = u32::MAX;
/// 本文の長さの上限。
const LONGEST_BODY: u32 = 0x0100_0000;

/// 本文のバイト。
fn body_of(state: &mut Sending<'_>, body: Va, length: u32) -> Result<Vec<u8>, Halt> {
    if body.get() == 0 || length == 0 {
        return Ok(Vec::new());
    }
    if length > LONGEST_BODY {
        return Err(case(WininetCase::LongText));
    }
    let mut bytes = vec![0; sake_num::host_len(length)];
    state.wire.guest.read_into(body, &mut bytes)?;
    Ok(bytes)
}

/// 要求のハンドルから読んだ、送る要求の材料。
struct Plan {
    session: u32,
    agent: Vec<u8>,
    /// HttpOpenRequest の接続の相手。
    origin: Server,
    /// 今の相手と道。
    place: Place,
    verb: Vec<u8>,
    headers: Vec<Header>,
    flags: u32,
    /// 確かめない検査の指定。
    security: Mask,
}

impl Plan {
    /// 認証の相手。
    fn authority(&self, state: &Sending<'_>) -> Authority {
        Authority { process: state.line.process, host: self.place.server.host.to_ascii_lowercase(), port: self.place.server.port }
    }

    /// URL (キャッシュの鍵)。相手の名前は大文字小文字を区別しない。
    fn url(&self) -> Vec<u8> {
        let scheme: &[u8] = if self.place.secure { b"https://" } else { b"http://" };
        [scheme, self.place.server.host.to_ascii_lowercase().as_slice(), b":", self.place.server.port.to_string().as_bytes(), &self.place.path].concat()
    }
}

/// 要求のハンドル `request` の材料。
fn plan(state: &Sending<'_>, request: u32) -> Result<Result<Plan, WinError>, Halt> {
    let (connection, headers, verb, path, secure, flags, held, moved) = match state.wire.handles.get(request) {
        None => return Ok(Err(WinError::INVALID_HANDLE)),
        Some(Entry { parent, node: Node::Request { headers, verb, path, secure, flags, security: held, moved, .. }, .. }) => {
            (*parent, headers.clone(), verb.clone(), path.clone(), *secure, *flags, *held, moved.clone())
        }
        Some(_) => return Ok(Err(WinError::code::<12018>())),
    };
    let (session, origin) = match state.wire.handles.get(connection) {
        Some(Entry { parent, node: Node::Connect { host, port, .. }, .. }) => (*parent, Server { host: host.clone(), port: *port }),
        _ => return Err(case(WininetCase::UnmeasuredSend)),
    };
    let agent = match state.wire.handles.get(session) {
        Some(Entry { node: Node::Internet { asynchronous: true, .. }, .. }) => return Err(case(WininetCase::AsynchronousSession)),
        Some(Entry { node: Node::Internet { agent, .. }, .. }) => agent.clone(),
        _ => return Err(case(WininetCase::UnmeasuredSend)),
    };
    let server = moved.absent_with(Absent::Unset, || origin.clone());
    Ok(Ok(Plan { session, agent, origin, place: Place { server, path, secure }, verb, headers, flags, security: held.opened(flags) }))
}

/// Cookie を選ぶ相手と道。
fn site_of(place: &Place) -> Site {
    Site { host: place.server.host.to_ascii_lowercase(), path: directory(&place.path), secure: place.secure }
}

/// HTTP の送受信は HttpOnly の Cookie も扱う。
const fn browser(state: &Sending<'_>) -> Caller {
    Caller { process: state.line.process, http_only: true }
}

/// 返事の `Set-Cookie` を順に保管庫へ書く。相手に合わないものは書かない。
fn remember(state: &mut Sending<'_>, request: u32, head: &Head) -> Result<(), Halt> {
    let place = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?.place;
    let site = site_of(&place);
    let caller = browser(state);
    for header in &head.headers {
        if header.name.eq_ignore_ascii_case(b"set-cookie")
            && let Ok(setting) = parse(&header.value).setting(&site, state.wall)
        {
            state.jar.store(setting, caller);
        }
    }
    Ok(())
}

/// 要求を組み立てて送り始め、送った見出しを覚える。
fn depart(state: &mut Sending<'_>, request: u32, plan: Plan, body: &[u8], leg: Leg) -> Result<Option<WinError>, Halt> {
    let lookup = cached::consult(state, &plan, body);
    let report = cached::before(&plan);
    let conditions = match &lookup {
        Lookup::Revalidate(conditions) => conditions.as_slice(),
        Lookup::Serve(..) | Lookup::Fetch | Lookup::Miss => &[],
    };
    let authority = plan.authority(state);
    let resent = matches!(state.wire.handles.get(request), Some(Entry { node: Node::Request { sent: Some(_), .. }, .. }));
    let Plan { session, agent, place, verb, headers, flags, security: asked, .. } = plan;
    let secure = place.secure;
    let presented = if flags & NO_AUTH == 0 { present::present(state, request, &authority, &verb, &place.path)? } else { None };
    let target = Destination { host: place.server.host.to_ascii_lowercase(), port: place.server.port, secure, ignored: asked.ignored() };
    let cookie = (flags & NO_COOKIES == 0).then(|| state.jar.header(&site_of(&place), browser(state), state.wall));
    let composed = Composed {
        verb: &verb, path: &place.path, headers: &headers, agent: &agent, host: &place.server.host, port: place.server.port, body,
        keep_connection: flags & KEEP_CONNECTION != 0, reload: flags & RELOAD != 0, leg, secure, resent,
        cookies: match &cookie {
            Some(value) => Cookies::Jar(value.as_deref()),
            None => Cookies::Caller,
        },
        authorization: presented.as_ref().map(|(value, _)| value.as_slice()),
        conditions,
    };
    let bytes = compose(&composed).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    // 送った見出しの問い合わせは、こちらで付けた Authorization を答えない
    let head = bytes.get(..bytes.len().saturating_sub(body.len())).absent_default(Absent::PastEnd);
    let head = match &presented {
        Some((value, _)) => present::without_authorization(head, value),
        None => Some(head.to_vec()),
    };
    let timeouts = state.wire.handles.get(request).map(|entry| entry.timeouts).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
    let journey = Journey { session, target, headless: verb.eq_ignore_ascii_case(b"HEAD"), bytes: bytes.clone(), timeouts };
    let asking = matches!(lookup, Lookup::Revalidate(_));
    let (report, failure) = match lookup {
        Lookup::Serve(head, body) => {
            state.exchanges.replay(&mut state.line, request, journey, Response::replayed(Some((head, body))));
            (cached::SERVED, None)
        }
        Lookup::Miss => {
            state.exchanges.replay(&mut state.line, request, journey, Response::replayed(None));
            (cached::NO_HEADERS, Some(WinError::code::<2>()))
        }
        Lookup::Fetch | Lookup::Revalidate(_) => {
            if !state.exchanges.start(&mut state.line, request, journey) {
                return Err(case(WininetCase::HandlesRunOut));
            }
            (report, None)
        }
    };
    if let Some(Entry { node: Node::Request { sent, response, headers: held, security, auth, report: told, revalidating, .. }, .. }) = state.wire.handles.get_mut(request) {
        *told = Some(report);
        *revalidating = asking;
        *security = asked;
        *sent = head;
        auth.sent = presented.map(|(_, sent)| sent);
        *response = None;
        *held = headers;
    }
    Ok(failure)
}

/// 前の呼び出しでたどった要求は、行き先へ直に送る。
fn leg(state: &Sending<'_>, request: u32, plan: &Plan) -> Leg {
    match state.wire.handles.get(request) {
        Some(Entry { node: Node::Request { moved: Some(_), .. }, .. }) => Leg::Followed { host_moved: plan.place.server != plan.origin },
        _ => Leg::First,
    }
}

/// 要求を組み立てて送り始める。断るなら最後のエラー。
///
/// # 契約
/// - 拒む: リダイレクトをたどった要求の送り直し、書けないヘッダーは `Refused`
/// - 後: 接続を始めるか覚えた返事を持たせて、要求の側の送った見出しを覚える @test(a_request_is_sent_and_read) @test(a_fresh_answer_is_served_again)
pub(super) fn begin(state: &mut Sending<'_>, (request, headers, headers_length, body, body_length): (Hinternet, Va, Number, Va, Number), strings: Kind) -> Result<Option<WinError>, Halt> {
    let mut plan = match plan(state, request.0)? {
        Ok(plan) => plan,
        Err(error) => return Ok(Some(error)),
    };
    if headers.get() != 0 && headers_length.0 != 0 {
        let lines = match headers_length.0 {
            UNTERMINATED => read(&mut state.wire.guest, headers, strings)?.absent_default(Absent::Omitted),
            count => read_counted(&mut state.wire.guest, headers, sake_num::host_len(count), strings)?,
        };
        add_lines(&mut plan.headers, &lines, ADD_IF_NEW).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    }
    let body = body_of(state, body, body_length.0)?;
    let leg = leg(state, request.0, &plan);
    depart(state, request.0, plan, &body, leg)
}

/// 返事を受けた後にすること。
pub(super) enum Verdict {
    /// 呼び出しは成功。
    Respond,
    /// 呼び出しは失敗。返事の見出しは問い合わせられる。
    Fail(WinError),
    /// 行き先を移した。古い返事を読み切ってから送る。
    Follow,
    /// 認証に答える。古い返事を読み切ってから送る。
    Answer,
}

/// 受け取った見出しを要求に覚え、行き先があれば移す。`hops` はここまでにたどった回数。
///
/// # 契約
/// - 拒む: 測っていない認証の方式、測っていないたどり方は `Refused`
/// - 後: たどれば要求の道・方法・ヘッダー・相手を移す @test(a_redirect_is_followed)
pub(super) fn received(state: &mut Sending<'_>, request: u32, hops: u32, first: bool) -> Result<Verdict, Halt> {
    let head = state.exchanges.flight(request).and_then(|flight| flight.response.head().cloned()).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
    if let Some(Entry { node: Node::Request { flags, .. }, .. }) = state.wire.handles.get(request)
        && *flags & NO_COOKIES == 0
    {
        remember(state, request, &head)?;
    }
    let head = cached::arrived(state, request, head)?;
    let answer = present::answered(state, request, &head, first)?;
    let Some(Entry { node: Node::Request { response, flags, .. }, .. }) = state.wire.handles.get_mut(request) else { return Err(case(WininetCase::UnmeasuredSend)) };
    if answer {
        *response = Some(Box::new(head));
        return Ok(Verdict::Answer);
    }
    let follows = moving(head.status) && *flags & NO_AUTO_REDIRECT == 0;
    let location = head.value(b"location").map(<[u8]>::to_vec);
    let status = head.status;
    *response = Some(Box::new(head));
    if !follows {
        return Ok(Verdict::Respond);
    }
    let plan = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?;
    let get = plan.verb == b"GET" || plan.verb == b"HEAD";
    let Some(location) = location else {
        return if get { Ok(Verdict::Fail(WinError::code::<12150>())) } else { Err(case(WininetCase::Redirects)) };
    };
    let next = match resolve(&plan.place, &location) {
        Ok(Target::Move(next)) => next,
        Ok(Target::Stay) if get => return Ok(Verdict::Respond),
        Err(Reject::Port) if get => return Ok(Verdict::Fail(WinError::code::<12005>())),
        Ok(Target::Stay) | Err(Reject::Port | Reject::Unmeasured) => return Err(case(WininetCase::Redirects)),
    };
    let verb = followed(status, &plan.verb).map_err(|_| case(WininetCase::Redirects))?;
    let other_host = next.server != plan.origin;
    // 相手が変わった後のもう一度のたどりと、本文のある GET のたどりは測っていない
    let had_body = get && matches!(state.wire.handles.get(request), Some(Entry { node: Node::Request { sent: Some(sent), .. }, .. }) if sent.windows(16).any(|window| window == b"Content-Length: "));
    if had_body || (hops > 0 && plan.place.server != plan.origin) {
        return Err(case(WininetCase::Redirects));
    }
    let Some(Entry { node: Node::Request { verb: held, path, headers, moved, secure, auth, .. }, .. }) = state.wire.handles.get_mut(request) else {
        return Err(case(WininetCase::UnmeasuredSend));
    };
    **auth = Auth::default();
    *path = next.path;
    *secure = next.secure;
    *moved = other_host.then_some(next.server);
    let Some(verb) = verb else {
        *moved = Some(moved.take().absent(Absent::Unset, plan.origin));
        return Ok(Verdict::Fail(WinError::code::<12168>()));
    };
    if hops >= MOST_HOPS {
        return Ok(Verdict::Fail(WinError::code::<12156>()));
    }
    if !get && verb != *held {
        headers.retain(|header| !header.name.eq_ignore_ascii_case(b"content-type"));
    }
    *held = verb;
    *moved = Some(moved.take().absent(Absent::Unset, plan.origin));
    Ok(Verdict::Follow)
}

/// 401 に答えて、同じ要求をもう一度送る。
pub(super) fn again(state: &mut Sending<'_>, request: u32, body: Va, length: u32) -> Result<Option<WinError>, Halt> {
    let plan = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?;
    let body = body_of(state, body, length)?;
    let leg = leg(state, request, &plan);
    depart(state, request, plan, &body, leg)
}

/// 移した行き先へ、本文の無い要求を送る。
pub(super) fn follow(state: &mut Sending<'_>, request: u32) -> Result<Option<WinError>, Halt> {
    let plan = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?;
    let leg = Leg::Followed { host_moved: plan.place.server != plan.origin };
    depart(state, request, plan, &[], leg)
}
