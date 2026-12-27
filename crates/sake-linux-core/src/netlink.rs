//! `AF_NETLINK` の経路の口 (`NETLINK_ROUTE`) の伝文の読み書き。口・番地・経路・規則・隣の一覧の問い合わせに答え、
//! 変える頼みは権限の無い利用者に断る。
//!
//! 機械の口は sake の決めたもの: ループバックの `lo` と、呼ぶ側が外への通信を引き受けていれば、
//! その番地だけを持つ `eth0`。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;

mod link;
mod route;

/// `AF_NETLINK`。
pub const FAMILY: u32 = 16;
/// `sockaddr_nl` の長さ。
pub const ADDRESS_LENGTH: usize = 12;
/// `nlmsghdr` の長さ。
const HEADER: usize = 16;
/// `RTM_NEWADDR`。
const NEW_ADDRESS: u16 = 20;
/// `RTM_GETADDR`。
const GET_ADDRESS: u16 = 22;
/// `RTM_GETLINK`。
const GET_LINK: u16 = 18;
/// `RTM_GETROUTE`。
const GET_ROUTE: u16 = 26;
/// `RTM_GETNEIGH`。
const GET_NEIGHBOUR: u16 = 30;
/// `RTM_GETRULE`。
const GET_RULE: u16 = 34;
/// `NLMSG_ERROR`。
const ERROR: u16 = 2;
/// 経路の口の伝文の種類の初め (`RTM_BASE`) と終わり (`RTM_MAX`)。
const ROUTE_KINDS: std::ops::RangeInclusive<u16> = 16..=123;
/// `NLM_F_ACK`。
const ACKNOWLEDGE: u16 = 4;
/// `NLM_F_CAPPED`: 返す伝文は見出しだけ。
const CAPPED: u16 = 0x100;
/// `NLMSG_DONE`。
const DONE: u16 = 3;
/// `NLM_F_MULTI`。
const MULTI: u16 = 2;
/// `NLM_F_REQUEST`。
const REQUEST: u16 = 1;
/// `NLM_F_DUMP`。
const DUMP: u16 = 0x300;
/// `IFA_F_PERMANENT`。
const PERMANENT: u8 = 0x80;

/// 問い合わせの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a> {
    /// 種類 (`RTM_*`)。
    pub kind: u16,
    /// `NLM_F_*`。
    pub flags: u16,
    /// 通し番号。
    pub sequence: u32,
    /// 見出しを含む伝文の全体。
    pub whole: &'a [u8],
}

/// 答えに添える、問い合わせの通し番号と尋ねたソケットの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asking {
    /// 通し番号。
    pub sequence: u32,
    /// ソケットの番号。
    pub port: u32,
}

/// ネットワークの口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interface {
    /// 口の番号。
    pub index: u32,
    /// 名前。
    pub name: &'static str,
    /// IPv4 の番地。
    pub address: [u8; 4],
    /// 網の長さ。
    pub prefix: u8,
    /// 届く範囲 (`RT_SCOPE_*`)。
    pub scope: u8,
    /// 口の種類。
    pub link: Link,
}

/// 口の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// ループバック。
    Loopback,
    /// 番地の層を持たない、外への口。
    Point,
}

/// 問い合わせへの返し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// 受ける順の伝文の束 (空なら何も返さない)。
    Told(Vec<Vec<u8>>),
    /// 特権のある利用者の、設定を変える頼み。
    Administration,
    /// 知らない問い合わせ。
    Unknown,
}

/// 機械の口。`outside` は外へ出るときの番地。
///
/// # 契約
/// - 後: 初めは `lo`、外があれば `eth0` が続く @test(sake-linux-core netlink::tests::the_addresses_are_listed)
#[must_use]
pub fn interfaces(outside: Option<[u8; 4]>) -> Vec<Interface> {
    let loopback = Interface { index: 1, name: "lo", address: [127, 0, 0, 1], prefix: 8, scope: 254, link: Link::Loopback };
    let device = outside.map(|address| Interface { index: 2, name: "eth0", address, prefix: 32, scope: 0, link: Link::Point });
    std::iter::once(loopback).chain(device).collect()
}

/// 送られた内容の問い合わせ。壊れた長さの先は読まない。
///
/// # 契約
/// - 後: 長さの合う伝文の順 @test(sake-linux-core netlink::tests::requests_are_read)
#[must_use]
pub fn requests(bytes: &[u8]) -> Vec<Request<'_>> {
    let mut found = Vec::new();
    let mut rest = bytes;
    while let Some(([a, b, c, d, e, f, g, h, i, j, k, l, _, _, _, _], _)) = rest.split_first_chunk::<HEADER>() {
        let length = u32::from_le_bytes([*a, *b, *c, *d]);
        let Ok(length) = usize::try_from(length) else { break };
        let Some(whole) = rest.get(..length).filter(|whole| whole.len() >= HEADER) else { break };
        found.push(Request { kind: u16::from_le_bytes([*e, *f]), flags: u16::from_le_bytes([*g, *h]), sequence: u32::from_le_bytes([*i, *j, *k, *l]), whole });
        let Some(next) = rest.get(length.next_multiple_of(4)..) else { break };
        rest = next;
    }
    found
}

/// `NLMSG_ERROR` の伝文一つ。`error` が 0 なら受け取りの知らせ。失敗には頼みの全体を、知らせには見出しだけを返す。
fn acknowledgement(request: &Request<'_>, asked: Asking, error: Option<Errno>) -> Vec<u8> {
    let (mut body, echoed, flags) = match error {
        Some(error) => (error.number().wrapping_neg().to_le_bytes().to_vec(), request.whole, 0),
        None => (vec![0; 4], request.whole.get(..HEADER).absent(Absent::PastEnd, request.whole), CAPPED),
    };
    body.extend_from_slice(echoed);
    let mut told = Vec::new();
    message(&mut told, ERROR, flags, asked, &body);
    told
}

/// 問い合わせ一つへの返し。`port` は尋ねたソケットの番号、`privileged` は特権のある利用者か。Linux の
/// `netlink_rcv_skb` と `rtnetlink_rcv_msg` の順に調べる。
///
/// # 契約
/// - 後: 頼みでない伝文と経路の口より前の種類は、求められた時だけ受け取りを知らせる @test(sake-linux-core netlink::tests::changes_are_refused)
/// - 後: 一覧でない経路の伝文は、特権が無ければ EPERM @test(sake-linux-core netlink::tests::changes_are_refused)
#[must_use]
pub fn reply(request: &Request<'_>, interfaces: &[Interface], port: u32, privileged: bool) -> Reply {
    let asked = Asking { sequence: request.sequence, port };
    let ignored = request.flags & REQUEST == 0 || request.kind < *ROUTE_KINDS.start();
    // (`rtgenmsg` の 1 バイトも無い伝文は、経路の口が何もせずに受け取る)
    if ignored || request.whole.len() <= HEADER {
        return Reply::Told(if request.flags & ACKNOWLEDGE == 0 { Vec::new() } else { vec![acknowledgement(request, asked, None)] });
    }
    if !ROUTE_KINDS.contains(&request.kind) {
        return Reply::Unknown;
    }
    // (種類の下の 2 ビットが 2 なら取得の頼み)
    if request.kind & 3 != 2 {
        return if privileged { Reply::Administration } else { Reply::Told(vec![acknowledgement(request, asked, Some(Errno::NotPermitted))]) };
    }
    if request.flags & DUMP != DUMP {
        return Reply::Unknown;
    }
    let family = request.whole.get(HEADER).copied().absent(Absent::Omitted, 0);
    // (IPv4 の他の家族の番地・経路・規則・隣は一つも無い)
    let inet = family == 0 || family == 2;
    let listed = match request.kind {
        // (口の一覧は、ブリッジ (7) の他はどの家族で尋ねても同じ)
        GET_LINK if family != 7 => link::listed(interfaces, asked),
        GET_ADDRESS if inet => addresses(interfaces, asked),
        GET_ROUTE if inet => route::routes(interfaces, asked),
        GET_RULE if inet => route::rules(asked),
        GET_ADDRESS | GET_ROUTE | GET_RULE | GET_NEIGHBOUR => Vec::new(),
        _ => return Reply::Unknown,
    };
    let mut done = Vec::new();
    message(&mut done, DONE, MULTI, asked, &[0; 4]);
    Reply::Told(if listed.is_empty() { vec![done] } else { vec![listed, done] })
}

/// 4 の境まで 0 で埋める。
fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}

/// 属性を一つ足す。
fn attribute(bytes: &mut Vec<u8>, kind: u16, value: &[u8]) {
    let [low, high, ..] = value.len().saturating_add(4).to_le_bytes();
    bytes.extend_from_slice(&[low, high]);
    bytes.extend_from_slice(&kind.to_le_bytes());
    bytes.extend_from_slice(value);
    align(bytes);
}

/// 4 バイトの値の属性を足す。
fn word(bytes: &mut Vec<u8>, kind: u16, value: u32) {
    attribute(bytes, kind, &value.to_le_bytes());
}

/// 属性の並びを値に持つ属性を足す。
fn nest(bytes: &mut Vec<u8>, kind: u16, fill: impl FnOnce(&mut Vec<u8>)) {
    let mut inner = Vec::new();
    fill(&mut inner);
    attribute(bytes, kind, &inner);
}

/// 見出しを付けた伝文を足す。
fn message(bytes: &mut Vec<u8>, kind: u16, flags: u16, Asking { sequence, port }: Asking, body: &[u8]) {
    let [a, b, c, d, ..] = body.len().saturating_add(HEADER).to_le_bytes();
    bytes.extend_from_slice(&[a, b, c, d]);
    bytes.extend_from_slice(&kind.to_le_bytes());
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&port.to_le_bytes());
    bytes.extend_from_slice(body);
    align(bytes);
}

/// `RTM_NEWADDR` の本体 (`ifaddrmsg` と属性)。
fn address_body(interface: &Interface) -> Vec<u8> {
    // (家族は AF_INET)
    let mut body = vec![2, interface.prefix, PERMANENT, interface.scope];
    body.extend_from_slice(&interface.index.to_le_bytes());
    attribute(&mut body, 1, &interface.address);
    attribute(&mut body, 2, &interface.address);
    attribute(&mut body, 3, &[interface.name.as_bytes(), &[0]].concat());
    attribute(&mut body, 8, &u32::from(PERMANENT).to_le_bytes());
    // (`ifa_cacheinfo`: 期限は無く、機械の始まりに作った)
    let forever = u32::MAX.to_le_bytes();
    attribute(&mut body, 6, &[forever, forever, [0; 4], [0; 4]].concat());
    body
}

/// 番地の一覧の伝文を並べたもの。
fn addresses(interfaces: &[Interface], asked: Asking) -> Vec<u8> {
    let mut listed = Vec::new();
    for interface in interfaces {
        message(&mut listed, NEW_ADDRESS, MULTI, asked, &address_body(interface));
    }
    listed
}

/// `sockaddr_nl` の番号と、聞きたい知らせの組。
///
/// # 契約
/// - 拒む: 12 バイトより短いか、家族が違えば EINVAL
/// - 後: [`address`] で作ったものは読み戻る @test(sake-linux-core netlink::tests::an_address_reads_back)
pub fn parse_address(bytes: &[u8]) -> Result<(u32, u32), Errno> {
    let Some(([a, b, _, _, c, d, e, f, g, h, i, j], _)) = bytes.split_first_chunk::<ADDRESS_LENGTH>() else { return Err(Errno::Invalid) };
    if u32::from(u16::from_le_bytes([*a, *b])) != FAMILY {
        return Err(Errno::Invalid);
    }
    Ok((u32::from_le_bytes([*c, *d, *e, *f]), u32::from_le_bytes([*g, *h, *i, *j])))
}

/// 番号 `port` の `sockaddr_nl`。
///
/// # 契約
/// - 後: [`parse_address`] で読み戻る @test(sake-linux-core netlink::tests::an_address_reads_back)
#[must_use]
pub const fn address(port: u32) -> [u8; ADDRESS_LENGTH] {
    let [a, b, c, d] = port.to_le_bytes();
    [16, 0, 0, 0, a, b, c, d, 0, 0, 0, 0]
}

#[cfg(test)]
mod tests;
