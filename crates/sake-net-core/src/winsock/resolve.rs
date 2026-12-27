//! `getaddrinfo` の、機械の外へ問わずに答えの決まる引き方。
//!
//! Windows 実機 (guest/winaddr.golden) で測った規則:
//! - 確かめる順は、引き方の語 (長さ・名前・番地・次が 0)、家族、種類、口の名前、名前。
//! - 口の名前は `strtoul` のように読む数 (前の空白と符号を受け、32 ビットを超えれば 0xFFFFFFFF、下の 16 ビットを使う。空の文字列は 0)
//!   か、services ファイルの名前 (大文字と小文字は区別しない)。名前の口は、TCP だけなら種類 1、UDP だけなら種類 2 の口になり、
//!   問う種類が合わなければ無い口。問う手順は答えに写すだけで、口を選ばない。
//! - 数の名前は旗 4 (AI_NUMERICHOST の値) を付けて返す。IPv4 は先頭の 0 の無い十進の四つの部品だけで、AI_NUMERICHOST を
//!   付けた問いだけが `inet_addr` の形を読む。IPv6 は `[...]`・`[...]:口` (口は捨てる)・`%番号` を受ける。
//! - 名前が無ければ、この機械の ::1 と 127.0.0.1 (AI_PASSIVE なら :: と 0.0.0.0)。`localhost` も ::1 と 127.0.0.1。
//! - よその機械の名前は呼ぶ側が引く ([`Elsewhere`])。この機械に外への IPv6 は無いので、答えは旗 0 の IPv4 の番地で、無ければ
//!   WSAHOST_NOT_FOUND。AF_INET6 は、AAAA のある名前が WSANO_DATA、無い名前が WSAHOST_NOT_FOUND。AI_CANONNAME の
//!   名前は DNS の答えた字のまま (大文字と小文字も)。
//! - AI_CANONNAME は先頭の答えにだけ名前を付ける。数の名前は番地と口の文字列、`localhost` はこの機械の名前。

use core::net::{Ipv4Addr, Ipv6Addr};

use sake_save::Save;

use crate::address;

mod services;
#[cfg(test)]
mod tests;

use services::SERVICES;

/// AI_PASSIVE。
const PASSIVE: u32 = 0x1;
/// AI_CANONNAME。
const CANONNAME: u32 = 0x2;
/// AI_NUMERICHOST。
const NUMERICHOST: u32 = 0x4;
/// AI_NUMERICSERV。
const NUMERICSERV: u32 = 0x8;
/// 答えを変えないと測った旗 (AI_ADDRCONFIG などを含む)。
const IGNORED: u32 = 0x10 | 0x100 | 0x400 | 0x800 | 0x1000 | 0x4000 | 0x8000_0000;
/// AF_UNSPEC。
const UNSPEC: u32 = 0;
/// AF_INET。
pub const INET: u32 = 2;
/// AF_INET6。
pub const INET6: u32 = 23;
/// SOCK_STREAM。
const STREAM: u32 = 1;
/// SOCK_DGRAM。
const DGRAM: u32 = 2;
/// 受ける種類の最大 (SOCK_RAW)。
const RAW: u32 = 3;

/// services ファイルの口の運び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Uses {
    Tcp,
    Udp,
    Both,
}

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

/// `strtoul` のように読む口の番号。
fn number(text: &[u8]) -> Option<u16> {
    if text.is_empty() {
        return Some(0);
    }
    let start = text.iter().position(|unit| !matches!(unit, 0x09..=0x0D | 0x20))?;
    let rest = text.get(start..)?;
    let (negative, digits) = match rest.split_first() {
        Some((b'-', digits)) => (true, digits),
        Some((b'+', digits)) => (false, digits),
        Some(_) | None => (false, rest),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value = Some(0u32);
    for unit in digits {
        let digit = char::from(*unit).to_digit(10)?;
        value = value.and_then(|value| value.checked_mul(10)?.checked_add(digit));
    }
    let value = match value {
        None => u32::MAX,
        Some(value) if negative => value.wrapping_neg(),
        Some(value) => value,
    };
    let [low, high, ..] = value.to_le_bytes();
    Some(u16::from_le_bytes([low, high]))
}

/// 口の名前 `service` の port と、問う種類 `socktype` に対する答えの種類。
fn port(service: Option<&[u8]>, (flags, socktype): (u32, u32)) -> Result<(u16, u32), Failure> {
    let Some(service) = service else { return Ok((0, socktype)) };
    if let Some(port) = number(service) {
        return Ok((port, socktype));
    }
    if flags & NUMERICSERV != 0 {
        return Err(Failure::NotFound);
    }
    let (port, uses) = SERVICES
        .iter()
        .find(|(names, ..)| names.iter().any(|name| name.as_bytes().eq_ignore_ascii_case(service)))
        .map(|&(_, port, uses)| (port, uses))
        .ok_or(Failure::Service)?;
    let answered = match (uses, socktype) {
        (Uses::Tcp, 0) => STREAM,
        (Uses::Udp, 0) => DGRAM,
        (Uses::Tcp, DGRAM) | (Uses::Udp, STREAM) => return Err(Failure::Service),
        (Uses::Tcp | Uses::Udp | Uses::Both, asked) => asked,
    };
    Ok((port, answered))
}

/// IPv6 の数の名前。`[...]:口` の口は捨てる。
fn six(node: &[u8]) -> Option<Address> {
    let text = core::str::from_utf8(node).ok()?;
    let text = match text.strip_prefix('[') {
        Some(rest) => {
            let (inside, after) = rest.split_once(']')?;
            let port = after.strip_prefix(':').filter(|port| !port.is_empty() && port.bytes().all(|unit| unit.is_ascii_digit()));
            if !after.is_empty() && port.is_none() {
                return None;
            }
            inside
        }
        None => text,
    };
    let (text, scope) = match text.split_once('%') {
        Some((text, scope)) if scope.bytes().all(|unit| unit.is_ascii_digit()) => (text, scope.parse().ok()?),
        Some(_) => return None,
        None => (text, 0),
    };
    Some(Address::V6 { address: text.parse::<Ipv6Addr>().ok()?.octets(), scope })
}

/// 数の名前の番地。
fn literal(node: &[u8], flags: u32) -> Option<Address> {
    if let Some(strict) = core::str::from_utf8(node).ok().and_then(|text| text.parse::<Ipv4Addr>().ok()) {
        return Some(Address::V4(strict.octets()));
    }
    if let Some(address) = six(node) {
        return Some(address);
    }
    if flags & NUMERICHOST == 0 || node.iter().any(|unit| matches!(unit, 0x09..=0x0D | 0x20)) {
        return None;
    }
    address::parsed(node).map(|value| Address::V4(value.to_be_bytes()))
}

/// 点でつないだよその機械の名前か: 英数字と `-` の、空でない部分が二つ以上で、最後の部分が数字だけでも `localhost` でもない。
fn elsewhere(node: &[u8]) -> bool {
    let mut last: &[u8] = &[];
    let mut parts = 0usize;
    for part in node.split(|unit| *unit == b'.') {
        if part.is_empty() {
            return false;
        }
        for unit in part {
            if !(unit.is_ascii_alphanumeric() || *unit == b'-') {
                return false;
            }
        }
        parts = parts.saturating_add(1);
        last = part;
    }
    parts >= 2 && !digits(last) && !last.eq_ignore_ascii_case(b"localhost")
}

/// 十進の数字だけか。
fn digits(text: &[u8]) -> bool {
    for unit in text {
        if !unit.is_ascii_digit() {
            return false;
        }
    }
    true
}

/// 誰も答えないと分かる名前か: 名前にならない字の並びか、数の形。
fn unanswered(node: &[u8]) -> bool {
    let mut numeric = matches!(node.first(), Some(b'0'..=b'9' | b' '));
    let mut nameless = false;
    for unit in node {
        numeric &= unit.is_ascii_hexdigit() || matches!(unit, b'x' | b'X' | b'.' | b' ');
        nameless |= matches!(unit, b':' | b'[' | b' ');
    }
    numeric || nameless
}

/// 番地と port の文字列 (port が 0 なら番地だけ)。
fn spelled(address: Address, port: u16) -> Result<Vec<u8>, Unmeasured> {
    let (host, bracketed) = match address {
        Address::V4(octets) => (Ipv4Addr::from(octets).to_string(), false),
        Address::V6 { address, scope } => {
            let six = Ipv6Addr::from(address);
            if address.iter().take(12).all(|byte| *byte == 0) && !six.is_unspecified() && !six.is_loopback() {
                return Err(Unmeasured::CompatibleName);
            }
            let zone = if scope == 0 { String::new() } else { format!("%{scope}") };
            (format!("{six}{zone}"), true)
        }
    };
    let text = match (port, bracketed) {
        (0, _) => host,
        (_, true) => format!("[{host}]:{port}"),
        (_, false) => format!("{host}:{port}"),
    };
    Ok(text.into_bytes())
}

/// この機械の番地 (IPv6 が先)。
const fn own(passive: bool) -> [Address; 2] {
    let (six, four) = if passive { (Ipv6Addr::UNSPECIFIED, Ipv4Addr::UNSPECIFIED) } else { (Ipv6Addr::LOCALHOST, Ipv4Addr::LOCALHOST) };
    [Address::V6 { address: six.octets(), scope: 0 }, Address::V4(four.octets())]
}

/// 家族 `family` の問いが受ける番地か。
const fn fits(family: u32, address: Address) -> bool {
    match address {
        Address::V4(_) => family == UNSPEC || family == INET,
        Address::V6 { .. } => family == UNSPEC || family == INET6,
    }
}

/// 名前 `node` の番地と、答えの旗と、先頭の答えの正しい名前。
fn found(node: Option<&[u8]>, (flags, port): (u32, u16), host: &[u8]) -> Result<(Vec<Address>, u32, Option<Vec<u8>>), Stop> {
    let canonical = flags & CANONNAME != 0;
    let Some(node) = node else {
        if canonical {
            return Err(Failure::Invalid.into());
        }
        return Ok((own(flags & PASSIVE != 0).to_vec(), 0, None));
    };
    if let Some(address) = literal(node, flags) {
        let name = if canonical { Some(spelled(address, port)?) } else { None };
        return Ok((vec![address], NUMERICHOST, name));
    }
    if flags & NUMERICHOST != 0 {
        return Err(Failure::NotFound.into());
    }
    if [&b"localhost"[..], b"localhost."].iter().any(|name| node.eq_ignore_ascii_case(name)) {
        return Ok((own(false).to_vec(), 0, canonical.then(|| host.to_vec())));
    }
    if node.eq_ignore_ascii_case(host) || !unanswered(node) {
        return Err(Unmeasured::OwnName.into());
    }
    Err(Failure::NotFound.into())
}

/// ADDRINFOA (32 ビット) の大きさ。
const HEADER: u32 = 32;

/// ゲストの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// このブロックの先頭。
    pub at: u32,
    /// 次の答えのブロック (無ければ 0)。
    pub next: u32,
}

/// 答えの SOCKADDR。
fn sockaddr(entry: &Entry) -> Vec<u8> {
    let port = entry.port.to_be_bytes();
    match entry.address {
        Address::V4(address) => {
            let mut out = [&[2, 0][..], &port, &address].concat();
            out.resize(16, 0);
            out
        }
        Address::V6 { address, scope } => [&[23, 0][..], &port, &[0; 4], &address, &scope.to_le_bytes()].concat(),
    }
}

/// 答え一つのブロック: ADDRINFOA、SOCKADDR、正しい名前と終わりの 0 の順。長さがブロックの大きさ。
///
/// # Errors
///
/// 番地が 32 ビットを超える置き場所は `None`。
#[must_use]
pub fn encoded(entry: &Entry, place: Place) -> Option<Vec<u8>> {
    let address = sockaddr(entry);
    let length = u32::try_from(address.len()).ok()?;
    let start = place.at.checked_add(HEADER)?;
    let name = match &entry.canonical {
        Some(_) => start.checked_add(length)?,
        None => 0,
    };
    let family = match entry.address {
        Address::V4(_) => INET,
        Address::V6 { .. } => INET6,
    };
    let mut block: Vec<u8> = [entry.flags, family, entry.socktype, entry.protocol, length, name, start, place.next].into_iter().flat_map(u32::to_le_bytes).collect();
    block.extend(address);
    if let Some(canonical) = &entry.canonical {
        block.extend_from_slice(canonical);
        block.push(0);
    }
    Some(block)
}

/// 問い `question` の答え。`host` はこの機械の名前。
///
/// # Errors
///
/// Windows が断る問いは [`Stop::Failed`]、答えを確かめていない問いは [`Stop::Unmeasured`]。
pub fn resolve(question: Question<'_>, host: &[u8]) -> Result<Vec<Entry>, Stop> {
    let [flags, family, socktype, protocol, length, name, address, next] = question.hints;
    if length != 0 || name != 0 || address != 0 || next != 0 {
        return Err(Failure::Hints.into());
    }
    if flags & !(PASSIVE | CANONNAME | NUMERICHOST | NUMERICSERV | IGNORED) != 0 {
        return Err(Unmeasured::Flags.into());
    }
    if !matches!(family, UNSPEC | INET | INET6) {
        return Err(Failure::Family.into());
    }
    if socktype > RAW {
        return Err(Failure::SocketType.into());
    }
    let (port, socktype) = port(question.service, (flags, socktype))?;
    if question.node.is_none() && question.service.is_none() {
        return Err(Failure::NotFound.into());
    }
    if let Some(node) = question.node
        && flags & NUMERICHOST == 0
        && literal(node, flags).is_none()
    {
        // (終わりの点は、根からの名前)
        let name = match node.split_last() {
            Some((b'.', name)) => name,
            Some(_) | None => node,
        };
        if elsewhere(name) && !name.eq_ignore_ascii_case(host) {
            let shape = Shape { port, socktype, protocol, family, canonical: flags & CANONNAME != 0 };
            return Err(Stop::Elsewhere(Elsewhere { name: name.to_vec(), shape }));
        }
    }
    let (addresses, flags, mut canonical) = found(question.node, (flags, port), host)?;
    let mut entries = Vec::new();
    for address in addresses {
        if fits(family, address) {
            entries.push(Entry { flags, socktype, protocol, address, port, canonical: canonical.take() });
        }
    }
    if entries.is_empty() {
        return Err(Failure::NotFound.into());
    }
    Ok(entries)
}
