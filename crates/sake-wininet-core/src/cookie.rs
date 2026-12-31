//! Cookie の保管庫と、`InternetSetCookie`・`InternetGetCookie`。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。
//! - Cookie は (ドメイン, パス) の束に分け、束は初めて作った順に並ぶ。空になった束も場所を保つ。
//! - 返すのは、ホストがドメインかその下にあり、要求の道のディレクトリがパスで始まる束の Cookie。パスの長い束が先で、同じ長さは束の順、
//!   束の中は作った順。同じ名前を書き直しても場所は変わらない。
//! - 期限の無い Cookie は作ったプロセスだけのもの。期限のある Cookie は全てのプロセスが読む。
//! - 一つのドメインは 180 個まで。超えれば一番前に書いた Cookie を捨てる。

pub mod calls;
pub mod line;
pub mod site;
#[cfg(test)]
mod tests;

use core::cmp::Reverse;

use kome::ProcessId;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use site::{Site, covers};

/// 一つのドメインの Cookie の数の上限。
const MOST_PER_DOMAIN: usize = 180;

/// Cookie 一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Cookie {
    name: Vec<u8>,
    value: Vec<u8>,
    secure: bool,
    http_only: bool,
    /// 期限 (FILETIME)。
    expires: Option<u64>,
    /// 書いた順の番号。
    written: u64,
    /// 期限の無い Cookie を作ったプロセス。
    owner: Option<ProcessId>,
}

impl Cookie {
    fn visible(&self, process: ProcessId) -> bool {
        self.owner.is_none_or(|owner| owner == process)
    }
}

/// (ドメイン, パス) の束。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Bucket {
    domain: Vec<u8>,
    path: Vec<u8>,
    cookies: Vec<Cookie>,
}

/// 期限の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expiry {
    /// 期限の無い Cookie。
    Session,
    /// この時刻まで。
    Until(u64),
    /// 過ぎた期限。同じ Cookie を消す。
    Gone,
}

/// 書く Cookie。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// ドメイン (小文字)。
    pub domain: Vec<u8>,
    /// パス。
    pub path: Vec<u8>,
    /// 名前。
    pub name: Vec<u8>,
    /// 値。
    pub value: Vec<u8>,
    /// https でだけ送る。
    pub secure: bool,
    /// HttpOnly。
    pub http_only: bool,
    /// 期限。
    pub expires: Expiry,
}

/// 読み書きする側。
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// HttpOnly の Cookie を読み書きできる。
    pub http_only: bool,
}

/// Cookie の保管庫。全てのプロセスで一つ。
#[derive(Clone, Debug, Default, Save)]
pub struct Jar {
    buckets: Vec<Bucket>,
    writes: u64,
}

impl Jar {
    /// `setting` を書く。HttpOnly を扱えない呼び出し側は、HttpOnly の Cookie を変えられず、偽を返す。
    ///
    /// # 契約
    /// - 後: 同じ (ドメイン, パス, 名前) は一つで、ドメインの数は上限まで @test(the_jar_keeps_one_cookie_per_name) @test(a_domain_keeps_the_newest)
    pub fn store(&mut self, setting: Setting, caller: Caller) -> bool {
        self.writes = self.writes.saturating_add(1);
        let found = self.buckets.iter().position(|bucket| bucket.domain == setting.domain && bucket.path == setting.path);
        let at = match found {
            Some(at) => at,
            None if setting.expires == Expiry::Gone => return true,
            None => {
                self.buckets.push(Bucket { domain: setting.domain.clone(), path: setting.path, cookies: Vec::new() });
                self.buckets.len().saturating_sub(1)
            }
        };
        let Some(bucket) = self.buckets.get_mut(at) else { return true };
        let same = bucket.cookies.iter().position(|cookie| cookie.name == setting.name && cookie.visible(caller.process));
        if let Some(at) = same
            && !caller.http_only
            && bucket.cookies.get(at).is_some_and(|cookie| cookie.http_only)
        {
            return false;
        }
        let (expires, owner) = match setting.expires {
            Expiry::Gone => {
                if let Some(at) = same {
                    bucket.cookies.remove(at);
                }
                return true;
            }
            Expiry::Session => (None, Some(caller.process)),
            Expiry::Until(time) => (Some(time), None),
        };
        let cookie = Cookie { name: setting.name, value: setting.value, secure: setting.secure, http_only: setting.http_only, expires, written: self.writes, owner };
        match same.and_then(|at| bucket.cookies.get_mut(at)) {
            Some(slot) => *slot = cookie,
            None => bucket.cookies.push(cookie),
        }
        self.trim(&setting.domain, caller.process);
        true
    }

    /// ドメイン `domain` の呼び出し側に見える Cookie を上限まで減らす。
    fn trim(&mut self, domain: &[u8], process: ProcessId) {
        loop {
            let mut count: usize = 0;
            let mut oldest: Option<u64> = None;
            for bucket in &self.buckets {
                if bucket.domain != domain {
                    continue;
                }
                for cookie in &bucket.cookies {
                    if cookie.visible(process) {
                        count = count.saturating_add(1);
                        oldest = Some(oldest.absent(Absent::Empty, cookie.written).min(cookie.written));
                    }
                }
            }
            if count <= MOST_PER_DOMAIN {
                return;
            }
            for bucket in &mut self.buckets {
                bucket.cookies.retain(|cookie| Some(cookie.written) != oldest);
            }
        }
    }

    /// `site` へ送る Cookie の文字列。一つも無ければ `None` (名前も値も空の Cookie だけなら空の文字列)。
    ///
    /// # 契約
    /// - 後: 上の順で `名前=値` (名前が空なら値) を `; ` でつなぐ @test(longer_paths_come_first) @test(secure_cookies_stay_on_https)
    #[must_use]
    pub fn header(&self, site: &Site, caller: Caller, now: u64) -> Option<Vec<u8>> {
        let mut matching = Vec::new();
        for bucket in &self.buckets {
            if covers(&bucket.domain, &site.host) && site.path.starts_with(&bucket.path) {
                matching.push(bucket);
            }
        }
        matching.sort_by_key(|bucket| Reverse(bucket.path.len()));
        let mut parts = Vec::new();
        for bucket in matching {
            for cookie in &bucket.cookies {
                if !cookie.visible(caller.process) || cookie.expires.is_some_and(|time| time <= now) {
                    continue;
                }
                if (cookie.secure && !site.secure) || (cookie.http_only && !caller.http_only) {
                    continue;
                }
                parts.push(if cookie.name.is_empty() { cookie.value.clone() } else { [cookie.name.as_slice(), b"=", &cookie.value].concat() });
            }
        }
        if parts.is_empty() { None } else { Some(parts.join(&b"; "[..])) }
    }

    /// プロセス `process` が終わった。そのプロセスだけの Cookie を捨てる。
    ///
    /// # 契約
    /// - 後: 期限のある Cookie は残る @test(a_process_takes_its_session_cookies)
    pub fn ended(&mut self, process: ProcessId) {
        for bucket in &mut self.buckets {
            bucket.cookies.retain(|cookie| cookie.owner != Some(process));
        }
    }
}
