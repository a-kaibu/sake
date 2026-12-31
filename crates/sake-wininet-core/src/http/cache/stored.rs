//! 覚える返事と、返すときと 304 を受けたときのヘッダー。

use kome::ProcessId;

use super::fresh::{Life, directives, stamp};
use super::{Asker, Stored};
use crate::http::Header;
use crate::http::head::Head;
use crate::time::{self, Reading};
use sake_kernel32_core::files::dostime::from_fields;

/// 覚えないヘッダー。`Expires` と `Last-Modified` は別に持ち、返すときに後ろに付ける。
const DROPPED: [&[u8]; 11] = [
    b"server", b"accept-ranges", b"cache-control", b"connection", b"proxy-connection", b"set-cookie", b"via", b"date", b"age",
    b"expires", b"last-modified",
];

/// 304 の返事から取らないヘッダー。`Content-` で始まるものも取らない。
const KEPT: [&[u8]; 7] = [b"etag", b"keep-alive", b"proxy-authenticate", b"upgrade", b"www-authenticate", b"x-frame-options", b"x-content-type-options"];

fn listed(list: &[&[u8]], name: &[u8]) -> bool {
    list.iter().any(|listed| name.eq_ignore_ascii_case(listed))
}

/// 304 の返事のヘッダー `name` で、覚えたものを置き換える。
fn replaces(name: &[u8]) -> bool {
    let content = name.get(..8).is_some_and(|start| start.eq_ignore_ascii_case(b"content-"));
    !content && !listed(&KEPT, name) && !listed(&DROPPED, name)
}

/// 返事を覚えてよい。状態が 200 で、`no-store` も `Vary: *` も無い。
///
/// # 契約
/// - 後: 覚えられる返事は状態 200 @test(only_plain_successes_are_storable)
#[must_use]
pub fn storable(head: &Head) -> bool {
    head.status == 200 && !uncacheable(head) && head.value(b"vary") != Some(b"*".as_slice())
}

/// 返事が、覚えてはいけないと言っている。`Cache-Control: no-store` か、部分の返事 (206)。
///
/// # 契約
/// - 後: 覚えてはいけない返事は覚えられない返事 @test(only_plain_successes_are_storable)
#[must_use]
pub fn uncacheable(head: &Head) -> bool {
    head.status == 206 || directives(head).iter().any(|directive| directive == b"no-store")
}

/// 新しさを言わない一時的な移り先の返事。これをたどった要求は、行き先を覚えても REQUEST_FLAGS が覚えを作れないと答える。
///
/// # 契約
/// - 後: 302・303・307 のうち `max-age` も `no-cache` も `Expires` も無いもの @test(only_silent_temporary_moves_are_unwritten)
#[must_use]
pub fn passing(head: &Head, now: u64) -> bool {
    matches!(head.status, 302 | 303 | 307) && matches!(Life::of(head, now), Life::Heuristic(_) | Life::Session)
}

/// `Last-Modified` の値を返すときの形にする。読めなければそのまま。
fn restated(text: &[u8], now: u64) -> Vec<u8> {
    let read = match time::parse(text, now) {
        Reading::Read { fields, valid: true } => from_fields(&fields.map(u64::from)),
        Reading::Read { .. } | Reading::Unknown => None,
    };
    match read {
        Some(time) => stamp(time),
        None => text.to_vec(),
    }
}

fn header(name: &[u8], value: Vec<u8>) -> Header {
    Header { name: name.to_vec(), value }
}

impl Stored {
    /// 返事 `head` の本文の無い覚え。`asker` が受けた。
    ///
    /// # 契約
    /// - 後: 覚えないヘッダーは持たない @test(a_shown_head_has_no_dropped_headers)
    #[must_use]
    pub fn new(head: &Head, asker: Asker) -> Self {
        let life = Life::of(head, asker.now);
        let modified = head.value(b"last-modified").map(|text| restated(text, asker.now));
        let mut kept = head.clone();
        kept.headers.retain(|header| !listed(&DROPPED, &header.name));
        let holder: Option<ProcessId> = Some(asker.process);
        Self { head: kept, modified, life, checked: asker.now, holder, body: Vec::new() }
    }

    /// 期限の内。
    pub(super) fn fresh(&self, asker: Asker) -> bool {
        match self.life {
            Life::Session => self.holder == Some(asker.process),
            Life::Heuristic(length) => asker.now < self.checked.saturating_add(length),
            life @ (Life::Never | Life::Seconds { .. } | Life::At(_)) => life.expiry(self.checked).is_some_and(|until| asker.now < until),
        }
    }

    /// 問い直すときに付ける条件。
    pub(super) fn conditions(&self) -> Vec<Header> {
        let since = self.modified.as_ref().map(|value| header(b"If-Modified-Since", value.clone()));
        let tag = self.head.value(b"etag").map(|value| header(b"If-None-Match", value.to_vec()));
        since.into_iter().chain(tag).collect()
    }

    /// 返す見出し。
    pub(super) fn shown(&self) -> Head {
        let mut head = self.head.clone();
        if let Some(until) = self.life.expiry(self.checked) {
            head.headers.push(header(b"Expires", stamp(until)));
        }
        if let Some(modified) = &self.modified {
            head.headers.push(header(b"Last-Modified", modified.clone()));
        }
        head
    }

    /// 304 の返事 `answer` を重ねる。
    pub(super) fn renew(&mut self, answer: &Head, asker: Asker) {
        let taken: Vec<&Header> = answer.headers.iter().filter(|header| replaces(&header.name)).collect();
        self.head.headers.retain(|kept| !taken.iter().any(|header| header.name.eq_ignore_ascii_case(&kept.name)));
        self.head.headers.extend(taken.into_iter().cloned());
        self.life = self.life.renewed(answer, asker.now);
        self.checked = asker.now;
        self.holder = Some(asker.process);
    }
}
