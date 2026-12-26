//! `AF_NETLINK` の経路の口 (`NETLINK_ROUTE`) の伝文の読み書き。番地の一覧の問い合わせ (`RTM_GETADDR`) に答える。
//!
//! 機械の口は sake の決めたもの: ループバックの `lo` と、呼ぶ側が外への通信を引き受けていれば、
//! その番地だけを持つ `eth0`。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;

/// `AF_NETLINK`。
pub const FAMILY: u32 = 16;
/// `sockaddr_nl` の長さ。
pub const ADDRESS_LENGTH: usize = 12;
/// `nlmsghdr` の長さ。
const HEADER: usize = 16;
/// `RTM_NEWADDR`。
const NEW_ADDRESS: u16 = 20;
/// `RTM_GETADDR`。
pub const GET_ADDRESS: u16 = 22;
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
pub struct Request {
    /// 種類 (`RTM_*`)。
    pub kind: u16,
    /// 通し番号。
    pub sequence: u32,
    /// 聞いている番地の家族 (0 は全部)。
    pub family: u8,
    /// 一覧の頼み (`NLM_F_REQUEST | NLM_F_DUMP`)。
    pub dump: bool,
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
}

/// 機械の口。`outside` は外へ出るときの番地。
///
/// # 契約
/// - 後: 初めは `lo`、外があれば `eth0` が続く @test(sake-linux-core netlink::tests::the_addresses_are_listed)
///
/// 篩型で絞らない: どの番地でも
#[must_use]
pub fn interfaces(outside: Option<[u8; 4]>) -> Vec<Interface> {
    let loopback = Interface { index: 1, name: "lo", address: [127, 0, 0, 1], prefix: 8, scope: 254 };
    let device = outside.map(|address| Interface { index: 2, name: "eth0", address, prefix: 32, scope: 0 });
    std::iter::once(loopback).chain(device).collect()
}

/// 送られた内容の問い合わせ。壊れた長さの先は読まない。
///
/// # 契約
/// - 後: 長さの合う伝文の順 @test(sake-linux-core netlink::tests::requests_are_read)
///
/// 篩型で絞らない: どの内容でも (ゲストが決める)
#[must_use]
pub fn requests(bytes: &[u8]) -> Vec<Request> {
    let mut found = Vec::new();
    let mut rest = bytes;
    while let Some(([a, b, c, d, e, f, g, h, i, j, k, l, _, _, _, _], _)) = rest.split_first_chunk::<HEADER>() {
        let length = u32::from_le_bytes([*a, *b, *c, *d]);
        let Ok(length) = usize::try_from(length) else { break };
        let Some(payload) = rest.get(HEADER..length) else { break };
        let flags = u16::from_le_bytes([*g, *h]);
        found.push(Request { kind: u16::from_le_bytes([*e, *f]), sequence: u32::from_le_bytes([*i, *j, *k, *l]), family: payload.first().copied().absent(Absent::Omitted, 0), dump: flags & (REQUEST | DUMP) == (REQUEST | DUMP) });
        let Some(next) = rest.get(length.next_multiple_of(4)..) else { break };
        rest = next;
    }
    found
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

/// 見出しを付けた伝文を足す。
fn message(bytes: &mut Vec<u8>, kind: u16, Asking { sequence, port }: Asking, body: &[u8]) {
    let [a, b, c, d, ..] = body.len().saturating_add(HEADER).to_le_bytes();
    bytes.extend_from_slice(&[a, b, c, d]);
    bytes.extend_from_slice(&kind.to_le_bytes());
    bytes.extend_from_slice(&MULTI.to_le_bytes());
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

/// 番地の一覧の答え: 番地の伝文を並べた一つと、終わりの一つ。IPv4 でない家族を尋ねたら、終わりだけ。
///
/// # 契約
/// - 後: 口ごとに一つの `RTM_NEWADDR`、最後に `NLMSG_DONE` @test(sake-linux-core netlink::tests::the_addresses_are_listed)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn address_dump(interfaces: &[Interface], family: u8, asked: Asking) -> Vec<Vec<u8>> {
    let mut listed = Vec::new();
    if family == 0 || family == 2 {
        for interface in interfaces {
            message(&mut listed, NEW_ADDRESS, asked, &address_body(interface));
        }
    }
    let mut done = Vec::new();
    message(&mut done, DONE, asked, &[0; 4]);
    if listed.is_empty() { vec![done] } else { vec![listed, done] }
}

/// `sockaddr_nl` の番号と、聞きたい知らせの組。
///
/// # 契約
/// - 拒む: 12 バイトより短いか、家族が違えば EINVAL
/// - 後: [`address`] で作ったものは読み戻る @test(sake-linux-core netlink::tests::an_address_reads_back)
///
/// 篩型で絞らない: どの内容でも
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
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn address(port: u32) -> [u8; ADDRESS_LENGTH] {
    let [a, b, c, d] = port.to_le_bytes();
    [16, 0, 0, 0, a, b, c, d, 0, 0, 0, 0]
}

#[cfg(test)]
mod tests;
