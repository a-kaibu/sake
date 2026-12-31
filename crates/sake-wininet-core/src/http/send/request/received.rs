//! 受け取った返事の見出しの扱い。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::{NO_AUTO_REDIRECT, NO_COOKIES, cached, plan, present, remember};
use crate::WininetCase;
use crate::auth::Auth;
use crate::http::redirect::{MOST_HOPS, Reject, Target, followed, moving, resolve};
use crate::http::send::Sending;
use crate::http::{Entry, Node, case};

/// 返事を受けた後にすること。
pub(in crate::http::send) enum Verdict {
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
pub(in crate::http::send) fn received(state: &mut Sending<'_>, request: u32, hops: u32, first: bool) -> Result<Verdict, Halt> {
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
    if follows {
        cached::leaving(state, request, &head);
    }
    let Some(Entry { node: Node::Request { response, .. }, .. }) = state.wire.handles.get_mut(request) else { return Err(case(WininetCase::UnmeasuredSend)) };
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
