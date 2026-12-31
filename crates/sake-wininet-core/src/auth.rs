//! HTTP の認証 (Basic と Digest) の覚え。通信はしない。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md の「認証」)。
//! - 覚えはプロセスごとで、相手 (名前とポート)・方式・realm の組に利用者と合言葉を一つ持つ。送った利用者と合言葉は、通らなくてもここに残る。
//! - 通った覚え (401 でない返事を受けた) は、その道のディレクトリの下の要求に 401 を待たずに付ける。
//! - 接続と要求のハンドルの利用者と合言葉は、設定してから一度使うまで覚えより先に使う。
//! - cnonce はプロセスをまたぐ通し番号の MD5 で、実行ごとに同じ値になる。

pub mod challenge;
pub mod digest;
#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::cookie::site::directory;
pub use challenge::{Challenge, Offer, choose};
use challenge::Method;
use digest::{Digest, Request};

/// 利用者の名前と合言葉。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Credentials {
    /// 利用者の名前。
    pub user: Vec<u8>,
    /// 合言葉。
    pub password: Vec<u8>,
}

impl Credentials {
    /// 名前も合言葉もある。片方だけでは認証に使わない。
    #[must_use]
    pub const fn complete(&self) -> bool {
        !self.user.is_empty() && !self.password.is_empty()
    }
}

/// 接続か要求のハンドルが持つ利用者と合言葉。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Login {
    /// 値。
    pub credentials: Credentials,
    /// 設定してから、まだ送っていない。
    pub fresh: bool,
}

impl Login {
    /// 開くときに渡された値。何か渡されていれば、まだ送っていない。
    #[must_use]
    pub const fn given(credentials: Credentials) -> Self {
        let fresh = !credentials.user.is_empty() || !credentials.password.is_empty();
        Self { credentials, fresh }
    }

    /// まだ送っていない、名前と合言葉の揃った値。
    #[must_use]
    pub const fn unused(&self) -> Option<&Credentials> {
        if self.fresh && self.credentials.complete() { Some(&self.credentials) } else { None }
    }
}

/// 相手。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Authority {
    /// 要求を出すプロセス。
    pub process: ProcessId,
    /// 小文字の名前。
    pub host: Vec<u8>,
    /// ポート。
    pub port: u16,
}

/// 認証の領域。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Space {
    /// 相手。
    pub authority: Authority,
    /// 方式。
    pub method: Method,
    /// realm。
    pub realm: Vec<u8>,
}

/// 領域の覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Known {
    /// 最後に送った利用者と合言葉。
    pub credentials: Credentials,
    /// 一度でも通った。
    pub proven: bool,
    /// Digest の今の値。
    pub digest: Option<Digest>,
}

impl Known {
    /// 覚えた利用者と合言葉の `Authorization` の値と、使った nonce。Digest は数を一つ進める。
    fn header(&mut self, realm: &[u8], request: Request<'_>) -> (Vec<u8>, Vec<u8>) {
        if let Some(state) = &mut self.digest {
            state.count = state.count.saturating_add(1);
            return (state.value(&self.credentials, realm, request), state.params.nonce.clone());
        }
        (digest::basic(&self.credentials), Vec::new())
    }
}

/// 要求のハンドルが送った認証。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Presented {
    /// 領域。
    pub space: Space,
    /// 利用者と合言葉。
    pub credentials: Credentials,
    /// Digest の nonce (Basic は空)。
    pub nonce: Vec<u8>,
}

/// 要求のハンドルの認証の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Auth {
    /// この要求が受けた 401 の問い。次の送りはこの領域の認証を 401 を待たずに付ける。
    pub asked: Option<(Space, Challenge)>,
    /// 今の送りに付けた認証。
    pub sent: Option<Presented>,
}

/// Basic と Digest に書けない、ASCII でない利用者の名前か合言葉 (どの符号化で送るかは測っていない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonAscii;

/// プロセスの認証の覚え。
#[derive(Debug, Default, Save)]
pub struct Vault {
    known: BTreeMap<Space, Known>,
    /// 道のディレクトリと、そこで通った領域。
    scopes: BTreeMap<(Authority, Vec<u8>), Space>,
    /// 作った cnonce の数。
    serial: u64,
}

impl Vault {
    /// `path` に 401 を待たずに付ける領域。一番長いディレクトリのものを選ぶ。
    ///
    /// # 契約
    /// - 後: `path` のディレクトリの頭に一致するディレクトリのうち一番長いものの領域 @test(the_longest_directory_wins)
    #[must_use]
    pub fn scope(&self, authority: &Authority, path: &[u8]) -> Option<Space> {
        let below = directory(path);
        let mut best: Option<(usize, &Space)> = None;
        for (key, space) in &self.scopes {
            let held = &key.1;
            if key.0 == *authority && below.starts_with(held) && best.is_none_or(|longest| held.len() > longest.0) {
                best = Some((held.len(), space));
            }
        }
        best.map(|longest| longest.1.clone())
    }

    /// 領域の覚え。
    #[must_use]
    pub fn known(&self, space: &Space) -> Option<&Known> {
        self.known.get(space)
    }

    /// 401 の問いを覚える。初めての領域は `candidate` を持つ覚えを作る。
    ///
    /// # 契約
    /// - 後: Digest は nonce が変われば cnonce を作り直して数を 0 にする @test(a_new_nonce_restarts_the_count)
    pub fn challenged(&mut self, space: &Space, challenge: &Challenge, candidate: &Credentials) {
        let known = match self.known.get(space) {
            Some(known) => known.clone(),
            None => Known { credentials: candidate.clone(), proven: false, digest: None },
        };
        let digest = challenge.digest.as_ref().map(|offered| match &known.digest {
            Some(held) if held.params.nonce == offered.nonce => Digest { params: offered.clone(), ..held.clone() },
            _ => {
                let serial = self.serial;
                self.serial = serial.wrapping_add(1);
                Digest::new(offered.clone(), serial)
            }
        });
        self.known.insert(space.clone(), Known { digest, ..known });
    }

    /// 領域 `space` の `Authorization` の値。`credentials` を覚えに書き、Digest は数を進める。覚えが無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: ASCII でない名前か合言葉は [`NonAscii`]
    /// - 後: Basic は base64 の `名前:合言葉`、Digest は数を一つ進めた応答 @test(measured_digest_responses) @test(basic_is_the_base64_pair)
    pub fn authorization(&mut self, space: &Space, credentials: &Credentials, request: Request<'_>) -> Result<Option<(Vec<u8>, Presented)>, NonAscii> {
        if !credentials.user.is_ascii() || !credentials.password.is_ascii() {
            return Err(NonAscii);
        }
        let Some(known) = self.known.get_mut(space) else { return Ok(None) };
        known.credentials = credentials.clone();
        let (value, nonce) = known.header(&space.realm, request);
        Ok(Some((value, Presented { space: space.clone(), credentials: credentials.clone(), nonce })))
    }

    /// 401 でない返事を受けた。領域は通ったことになる。
    ///
    /// # 契約
    /// - 後: 道のディレクトリの下の要求に領域を付ける @test(the_longest_directory_wins)
    pub fn succeeded(&mut self, space: &Space, path: &[u8]) {
        if let Some(known) = self.known.get_mut(space) {
            known.proven = true;
        }
        self.cover(space, path);
    }

    /// 道のディレクトリを領域のものにする。
    pub fn cover(&mut self, space: &Space, path: &[u8]) {
        self.scopes.insert((space.authority.clone(), directory(path)), space.clone());
    }

    /// プロセス `process` の覚えを捨てる。
    ///
    /// # 契約
    /// - 後: そのプロセスの覚えは無く、他のプロセスの覚えは残る @test(a_process_takes_its_memory_with_it)
    pub fn ended(&mut self, process: ProcessId) {
        self.known.retain(|space, _| space.authority.process != process);
        self.scopes.retain(|(authority, _), _| authority.process != process);
    }
}
