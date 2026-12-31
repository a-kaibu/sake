//! 要求とキャッシュ。送る前に覚えを引き、返事を受けたら覚えを直す。

use sake_net_core::inet::outbound::Checks;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::{NO_CACHE_WRITE, Plan, RELOAD, plan};
use crate::WininetCase;
use crate::http::cache::{Asker, Lookup, Policy, Stored, passing, storable, uncacheable};
use crate::http::compose::Leg;
use crate::http::head::Head;
use crate::http::response::Response;
use crate::http::send::Sending;
use crate::http::{Entry, Node, case};

/// INTERNET_FLAG_FROM_CACHE。
const FROM_CACHE: u32 = 0x0100_0000;
/// INTERNET_FLAG_RESYNCHRONIZE。
const RESYNCHRONIZE: u32 = 0x0000_0800;
/// INTERNET_FLAG_HYPERLINK。
const HYPERLINK: u32 = 0x0000_0400;
/// INTERNET_REQFLAG_FROM_CACHE。
pub(super) const SERVED: u32 = 0x1;
/// INTERNET_REQFLAG_NO_HEADERS。
pub(super) const NO_HEADERS: u32 = 0x8;
/// INTERNET_REQFLAG_CACHE_WRITE_DISABLED。
pub(super) const NOT_WRITTEN: u32 = 0x40;
/// 呼んだ側が付けると覚えを使わないヘッダー。
const BYPASSING: [&[u8]; 3] = [b"if-modified-since", b"if-none-match", b"range"];

const fn asker(state: &Sending<'_>) -> Asker {
    Asker { process: state.line.process, now: state.wall }
}

/// 送る前の REQUEST_FLAGS。
pub(super) fn before(plan: &Plan) -> u32 {
    if plan.verb == b"GET" && plan.flags & NO_CACHE_WRITE == 0 { 0 } else { NOT_WRITTEN }
}

/// 要求 `plan` を送る前に覚えを引く。本文を送る GET でない要求は、その URL の覚えを捨てる。
pub(super) fn consult(state: &mut Sending<'_>, plan: &Plan, body: &[u8]) -> Lookup {
    if plan.verb != b"GET" {
        if !body.is_empty() {
            state.cache.forget(&plan.url());
        }
        return Lookup::Fetch;
    }
    let only = plan.flags & FROM_CACHE != 0;
    let bypassed = plan.headers.iter().any(|header| BYPASSING.iter().any(|name| header.name.eq_ignore_ascii_case(name)));
    if bypassed {
        return if only { Lookup::Miss } else { Lookup::Fetch };
    }
    let policy = if only {
        Policy::Only
    } else if plan.flags & RELOAD != 0 {
        return Lookup::Fetch;
    } else if plan.flags & RESYNCHRONIZE != 0 {
        Policy::Resynchronize
    } else if plan.flags & HYPERLINK != 0 {
        Policy::Hyperlink
    } else {
        Policy::Usual
    };
    state.cache.look(&plan.url(), policy, asker(state))
}

/// 返事の見出し `head` を受けた要求の、覚えを直す。返すのは呼んだ側に見せる見出し (304 なら覚えた返事)。
pub(super) fn arrived(state: &mut Sending<'_>, request: u32, head: Head) -> Result<Head, Halt> {
    let Some(Entry { node: Node::Request { report, revalidating, .. }, .. }) = state.wire.handles.get(request) else { return Ok(head) };
    let (report, revalidating) = (report.absent(Absent::Unset, 0), *revalidating);
    if report & SERVED != 0 {
        return Ok(head);
    }
    let plan = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?;
    if plan.verb != b"GET" {
        return Ok(head);
    }
    let url = plan.url();
    let asker = asker(state);
    if revalidating && head.status == 304 {
        let Some((shown, body)) = state.cache.renew(&url, &head, asker) else { return Ok(head) };
        let flight = state.exchanges.flight(request).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
        flight.response = Response::replayed(Some((shown.clone(), body)));
        reported(state, request, report | SERVED);
        return Ok(shown);
    }
    if plan.flags & NO_CACHE_WRITE == 0 {
        state.cache.answered(&url, head.status);
        // 証明書の誤りを無視する要求の返事は覚えない
        if storable(&head) && plan.security.ignored() == Checks::default() {
            let flight = state.exchanges.flight(request).ok_or_else(|| case(WininetCase::UnmeasuredSend))?;
            flight.keep(url, Stored::new(&head, asker));
        }
    }
    if uncacheable(&head) {
        reported(state, request, report | NOT_WRITTEN);
    }
    Ok(head)
}

/// 移り先へ送る要求が、前の返事から引き継ぐ REQUEST_FLAGS。
pub(super) fn carried(state: &Sending<'_>, request: u32, leg: Leg) -> u32 {
    match (leg, state.wire.handles.get(request)) {
        (Leg::Followed { .. }, Some(Entry { node: Node::Request { report: Some(report), .. }, .. })) => report & NOT_WRITTEN,
        _ => 0,
    }
}

/// たどる返事 `head` が、要求の REQUEST_FLAGS に残すもの。
pub(super) fn leaving(state: &mut Sending<'_>, request: u32, head: &Head) {
    if passing(head, state.wall)
        && let Some(Entry { node: Node::Request { report: Some(report), .. }, .. }) = state.wire.handles.get_mut(request)
    {
        *report |= NOT_WRITTEN;
    }
}

/// 要求の REQUEST_FLAGS を `value` にする。
fn reported(state: &mut Sending<'_>, request: u32, value: u32) {
    if let Some(Entry { node: Node::Request { report, .. }, .. }) = state.wire.handles.get_mut(request) {
        *report = Some(value);
    }
}
