//! 要求のハンドルと認証の覚えの間。どれを付けて送り、401 にどう答えるかを決める。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md の「認証」)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::super::super::compose::path_bytes;
use super::super::super::head::Head;
use super::super::super::{Entry, Node, case};
use super::super::Sending;
use super::{NO_AUTH, plan};
use crate::WininetCase;
use crate::auth::digest::Request;
use crate::auth::{Authority, Credentials, Offer, Presented, Space, choose};

/// 要求か接続のハンドルにある、まだ送っていない利用者と合言葉。`consume` なら送ったことにする。
fn unused(state: &mut Sending<'_>, request: u32, consume: bool) -> Option<Credentials> {
    let connection = state.wire.handles.get(request)?.parent;
    for handle in [request, connection] {
        let Some(Entry { node: Node::Request { login, .. } | Node::Connect { login, .. }, .. }) = state.wire.handles.get_mut(handle) else { continue };
        if let Some(credentials) = login.unused().cloned() {
            login.fresh = !consume;
            return Some(credentials);
        }
    }
    None
}

/// 要求か接続のハンドルに、名前と合言葉の揃った値がある。
fn has_login(state: &Sending<'_>, request: u32) -> bool {
    let Some(entry) = state.wire.handles.get(request) else { return false };
    for handle in [request, entry.parent] {
        let Some(Entry { node: Node::Request { login, .. } | Node::Connect { login, .. }, .. }) = state.wire.handles.get(handle) else { continue };
        if login.credentials.complete() {
            return true;
        }
    }
    false
}

/// 送る `Authorization` の値と、送ったことの覚え。付けないなら `None`。
pub(super) fn present(state: &mut Sending<'_>, request: u32, authority: &Authority, verb: &[u8], path: &[u8]) -> Result<Option<(Vec<u8>, Presented)>, Halt> {
    let Some(Entry { node: Node::Request { auth, .. }, .. }) = state.wire.handles.get(request) else { return Ok(None) };
    let asked = auth.asked.clone().filter(|(space, _)| space.authority == *authority);
    let sent = auth.sent.as_ref().map(|sent| sent.space.clone()).filter(|space| space.authority == *authority);
    let remembered = asked.as_ref().map(|(space, _)| space.clone()).or(sent);
    let Some(space) = remembered.or_else(|| state.vault.scope(authority, path)) else { return Ok(None) };
    // 401 を受けた後で利用者と合言葉を設定した要求は、問いを覚えていてそのまま答える
    if state.vault.known(&space).is_none()
        && let Some((_, challenge)) = &asked
        && let Some(fresh) = unused(state, request, false)
    {
        state.vault.challenged(&space, challenge, &fresh);
    }
    let Some(cached) = state.vault.known(&space).map(|known| known.credentials.clone()) else { return Ok(None) };
    let credentials = unused(state, request, true).absent(Absent::Unset, cached);
    let uri = path_bytes(path).map_err(|_| case(WininetCase::UnmeasuredSend))?;
    state.vault.authorization(&space, &credentials, Request { verb, uri: &uri }).map_err(|_| case(WininetCase::NonAsciiText))
}

/// 返事を認証の覚えに写す。利用者と合言葉を付けて送り直すなら `true`。
///
/// # 契約
/// - 拒む: 利用者と合言葉があるときの、測っていない認証の方式は `Refused`
/// - 後: 401 でない返事は送った認証を通ったことにする。401 は、送ったのと違う利用者と合言葉があるか、nonce が古いだけなら送り直す
///   @test(a_challenge_is_answered) @test(sake::guests wininetauth::the_default_host_matches_windows)
pub(super) fn answered(state: &mut Sending<'_>, request: u32, head: &Head, first: bool) -> Result<bool, Halt> {
    let again = challenged(state, request, head, first)?;
    // 401 を待たずに付けた認証が断られて返す接続は、要求のハンドルが持ったまま他の要求に使わせない
    if !again && first && head.status == 401 && matches!(state.wire.handles.get(request), Some(Entry { node: Node::Request { auth, .. }, .. }) if auth.sent.is_some()) {
        state.exchanges.hold(request);
    }
    Ok(again)
}

/// [`answered`] の、覚えへの写しと送り直すかの判断。
fn challenged(state: &mut Sending<'_>, request: u32, head: &Head, first: bool) -> Result<bool, Halt> {
    let plan = plan(state, request)?.map_err(|_| case(WininetCase::UnmeasuredSend))?;
    let authority = plan.authority(state);
    let Some(Entry { node: Node::Request { auth, flags, .. }, .. }) = state.wire.handles.get(request) else { return Ok(false) };
    let (sent, answers) = (auth.sent.clone(), *flags & NO_AUTH == 0);
    if head.status != 401 {
        if let Some(sent) = sent {
            state.vault.succeeded(&sent.space, &plan.place.path);
        }
        return Ok(false);
    }
    // 401 の返事はキャッシュに入らない
    state.exchanges.forget(&plan.url());
    if !answers {
        return Ok(false);
    }
    let mut values = Vec::new();
    for header in &head.headers {
        if header.name.eq_ignore_ascii_case(b"www-authenticate") {
            values.push(header.value.as_slice());
        }
    }
    let challenge = match choose(&values) {
        Offer::Use(challenge) => challenge,
        Offer::Unmeasured if has_login(state, request) => return Err(case(WininetCase::Authentication)),
        Offer::Unsupported => return Ok(first),
        Offer::Unmeasured | Offer::Nothing => return Ok(false),
    };
    let space = Space { authority, method: challenge.method, realm: challenge.realm.clone() };
    if let Some(Entry { node: Node::Request { auth, .. }, .. }) = state.wire.handles.get_mut(request) {
        auth.asked = Some((space.clone(), challenge.clone()));
    }
    let fresh = unused(state, request, false);
    let Some(candidate) = fresh.or_else(|| state.vault.known(&space).map(|known| known.credentials.clone())) else { return Ok(false) };
    state.vault.challenged(&space, &challenge, &candidate);
    let nonce = challenge.digest.as_ref().map(|offered| offered.nonce.as_slice());
    let repeated = sent.is_some_and(|sent| sent.space == space && sent.credentials == candidate && !(challenge.stale && nonce != Some(sent.nonce.as_slice())));
    if repeated {
        return Ok(false);
    }
    if state.vault.known(&space).is_some_and(|known| known.proven) {
        state.vault.cover(&space, &plan.place.path);
    }
    Ok(true)
}

/// 見出し `head` の終わりの、付けた `Authorization: value` の行を除く。
pub(super) fn without_authorization(head: &[u8], value: &[u8]) -> Option<Vec<u8>> {
    let line = [b"Authorization: ".as_slice(), value, b"\r\n\r\n"].concat();
    Some([head.strip_suffix(line.as_slice())?, b"\r\n"].concat())
}
