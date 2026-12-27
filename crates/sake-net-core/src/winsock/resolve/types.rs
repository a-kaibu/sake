//! getaddrinfo の問いと答えと失敗の型。

use sake_save::Save;
use super::INET6;

/// 問い。
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    /// 名前。
    pub node: Option<&'a [u8]>,
    /// 口の名前。
    pub service: Option<&'a [u8]>,
    /// 引き方の ADDRINFOA の八つの語 (無ければ全て 0)。
    pub hints: [u32; 8],
}

/// 答えの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// IPv4。
    V4([u8; 4]),
    /// IPv6 と、相手の区域の番号。
    V6 {
        /// 番地。
        address: [u8; 16],
        /// 区域の番号。
        scope: u32,
    },
}

/// 答え一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 旗。
    pub flags: u32,
    /// 種類。
    pub socktype: u32,
    /// 手順。
    pub protocol: u32,
    /// 番地。
    pub address: Address,
    /// port。
    pub port: u16,
    /// 正しい名前。
    pub canonical: Option<Vec<u8>>,
}

/// Windows が断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// WSANO_RECOVERY。
    Hints,
    /// WSAEAFNOSUPPORT。
    Family,
    /// WSAESOCKTNOSUPPORT。
    SocketType,
    /// WSATYPE_NOT_FOUND。
    Service,
    /// WSAHOST_NOT_FOUND。
    NotFound,
    /// WSAEINVAL。
    Invalid,
    /// WSANO_DATA。
    NoData,
}

/// 答えを確かめていない問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 旗。
    Flags,
    /// この機械の名前か、よその機械とも数とも分からない名前。
    OwnName,
    /// 先頭の 96 ビットが 0 の IPv6 の番地の文字列。
    CompatibleName,
}

/// 名前を引く相手に問う、よその機械の名前の問い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    /// 引く名前。
    pub name: Vec<u8>,
    /// 答えに付けるもの。
    pub shape: Shape,
}

/// 引いた番地に付けて答えにするもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    /// port。
    #[save(1)]
    pub port: u16,
    /// 種類。
    #[save(2)]
    pub socktype: u32,
    /// 手順。
    #[save(3)]
    pub protocol: u32,
    /// 問う家族。
    #[save(4)]
    pub family: u32,
    /// AI_CANONNAME。
    #[save(5)]
    pub canonical: bool,
}

impl Shape {
    /// 呼ぶ側の引いたもの `found` の答え (同じ番地は一つ)。
    ///
    /// # Errors
    ///
    /// AF_INET6 は、AAAA があれば [`Failure::NoData`]。他は、IPv4 の番地が一つも無ければ [`Failure::NotFound`]。
    pub fn answered(self, found: &Found) -> Result<Vec<Entry>, Failure> {
        if self.family == INET6 {
            return Err(if found.six { Failure::NoData } else { Failure::NotFound });
        }
        let mut canonical = found.canonical.as_deref().filter(|_| self.canonical).map(|name| match name.split_last() {
            Some((b'.', name)) => name.to_vec(),
            Some(_) | None => name.to_vec(),
        });
        let mut entries: Vec<Entry> = Vec::new();
        for &address in &found.four {
            let address = Address::V4(address);
            if !entries.iter().any(|entry| entry.address == address) {
                entries.push(Entry { flags: 0, socktype: self.socktype, protocol: self.protocol, address, port: self.port, canonical: canonical.take() });
            }
        }
        if entries.is_empty() {
            return Err(Failure::NotFound);
        }
        Ok(entries)
    }
}

/// 呼ぶ側が名前を引いて得たもの。引けない名前は何も無い。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// IPv4 の番地 (引いた順)。
    pub four: Vec<[u8; 4]>,
    /// AAAA がある。
    pub six: bool,
    /// 正しい名前。
    pub canonical: Option<Vec<u8>>,
}

/// 答えないわけ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Windows が断る。
    Failed(Failure),
    /// よその機械の名前で、引く相手に問う。相手が居なければ [`Failure::NotFound`]。
    Elsewhere(Elsewhere),
    /// 答えを確かめていない。
    Unmeasured(Unmeasured),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        Stop::Failed(failure)
    }
}

impl From<Unmeasured> for Stop {
    fn from(unmeasured: Unmeasured) -> Stop {
        Stop::Unmeasured(unmeasured)
    }
}
