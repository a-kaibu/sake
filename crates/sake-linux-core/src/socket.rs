//! ソケットの呼び出しの引数の判断 (Linux の `__sys_socket`・`unix_create`・`unix_mkname`)。

use crate::errno::Errno;

/// AF_UNIX。
pub const LOCAL: u32 = 1;
/// AF_INET。
pub const INTERNET: u32 = 2;
/// IPPROTO_TCP。
const TCP: u32 = 6;
/// IPPROTO_UDP。
const UDP: u32 = 17;
/// IPPROTO_ICMP。
const ICMP: u32 = 1;
/// IPPROTO_MPTCP。
const MULTIPATH: u32 = 262;
/// プロトコルの番号の数 (`IPPROTO_MAX`)。
const PROTOCOLS: u32 = 263;
/// SOCK_PACKET。
const WIRE: u32 = 10;
/// SOCK_STREAM。
const STREAM: u32 = 1;
/// SOCK_DGRAM。
const DATAGRAM: u32 = 2;
/// SOCK_RAW (AF_UNIX では SOCK_DGRAM になる)。
const RAW: u32 = 3;
/// SOCK_SEQPACKET。
const PACKET: u32 = 5;
/// `AF_UNSPEC`。
const UNSPECIFIED: u32 = 0;
/// 知られている家族の数 (`NPROTO`)。
const FAMILIES: u32 = 46;
/// 知られている種類の数 (`SOCK_MAX`)。
const KINDS: u32 = 11;
/// 種類の下の、旗でない所。
const KIND: u32 = 0xF;
/// SOCK_NONBLOCK。
const NONBLOCK: u32 = 0o4000;
/// SOCK_CLOEXEC。
const CLOSE_ON_EXEC: u32 = 0o2_000_000;
/// `sockaddr_un` の長さ (種類の 2 バイトと、名前の 108 バイト)。
pub const ADDRESS_LIMIT: u32 = 110;

/// AF_UNIX のソケットの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// SOCK_STREAM。
    Stream,
    /// SOCK_DGRAM。
    Datagram,
    /// SOCK_SEQPACKET。
    Packet,
}

/// 作るソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// 種類。
    pub kind: Kind,
    /// SOCK_CLOEXEC。
    pub close_on_exec: bool,
    /// SOCK_NONBLOCK。
    pub nonblocking: bool,
}

/// `socket` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 家族。
    pub domain: u32,
    /// 種類と旗。
    pub kind: u32,
    /// プロトコル。
    pub protocol: u32,
}

/// 種類の引数に、知らない旗が無いか。
///
/// # 契約
/// - 後: SOCK_NONBLOCK と SOCK_CLOEXEC の他の旗があれば偽 @test(sake-linux-core socket::tests::the_type_carries_the_flags)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn known_flags(kind: u32) -> bool {
    kind & !(KIND | NONBLOCK | CLOSE_ON_EXEC) == 0
}

/// `AF_NETLINK` の `socket`。経路の口なら `SOCK_RAW` かと作るソケット、他の口は `None`。
///
/// # 契約
/// - 拒む: 知らない旗なら EINVAL、生と伝文の他の種類は ESOCKTNOSUPPORT、プロトコルが口の数を超えれば EPROTONOSUPPORT
/// - 後: 種類と旗 @test(sake-linux-core socket::tests::a_route_socket_is_decided_by_type_and_protocol)
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
pub const fn route(asked: Asked) -> Result<Option<(bool, Made)>, Errno> {
    if !known_flags(asked.kind) {
        return Err(Errno::Invalid);
    }
    let raw = match asked.kind & KIND {
        RAW => true,
        DATAGRAM => false,
        _ => return Err(Errno::KindNotSupported),
    };
    // (`MAX_LINKS` は 32)
    match asked.protocol {
        0 => Ok(Some((raw, Made { kind: Kind::Datagram, close_on_exec: asked.kind & CLOSE_ON_EXEC != 0, nonblocking: asked.kind & NONBLOCK != 0 }))),
        1..32 => Ok(None),
        _ => Err(Errno::ProtocolNotSupported),
    }
}

/// `AF_INET` の `socket`。TCP なら作るソケット、Linux にはある他の使い方なら `None`。
///
/// # 契約
/// - 拒む: プロトコルが番号の数を超えれば EINVAL、種類に合わなければ EPROTONOSUPPORT、特権なく生のソケットや SOCK_PACKET なら
///   EPERM、ICMP の伝文は EACCES (`ping_group_range` の既定)、知らない種類は ESOCKTNOSUPPORT
/// - 後: 種類と旗 @test(sake-linux-core socket::tests::an_internet_socket_is_decided_by_type_and_protocol)
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
pub const fn internet(asked: Asked, privileged: bool) -> Result<Option<Made>, Errno> {
    let flags = asked.kind & !KIND;
    if !known_flags(asked.kind) || asked.kind & KIND >= KINDS || asked.protocol >= PROTOCOLS {
        return Err(Errno::Invalid);
    }
    let made = Made { kind: Kind::Stream, close_on_exec: flags & CLOSE_ON_EXEC != 0, nonblocking: flags & NONBLOCK != 0 };
    match (asked.kind & KIND, asked.protocol) {
        (STREAM, 0 | TCP) => Ok(Some(made)),
        (DATAGRAM, 0 | UDP) => Ok(Some(Made { kind: Kind::Datagram, ..made })),
        (STREAM, MULTIPATH) => Ok(None),
        (DATAGRAM, ICMP) => Err(Errno::Access),
        (STREAM | DATAGRAM, _) | (RAW, 0) => Err(Errno::ProtocolNotSupported),
        (RAW | WIRE, _) if !privileged => Err(Errno::NotPermitted),
        (RAW | WIRE, _) => Ok(None),
        _ => Err(Errno::KindNotSupported),
    }
}

/// 設定の階層。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// `SOL_SOCKET`。
    Socket,
    /// `SOL_IP`。
    Internet,
}

/// 階層の番号の意味。扱わない番号は `None`。
///
/// # 契約
/// - 後: 番号は `SOL_*` の値 @test(sake-linux-core socket::tests::only_known_settings_are_read)
///
/// 篩型で絞らない: 番号はどれでも (ゲストが決める)
#[must_use]
pub const fn level(number: u32) -> Option<Level> {
    match number {
        0 => Some(Level::Internet),
        1 => Some(Level::Socket),
        _ => None,
    }
}

/// 値を聞ける設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `SO_ERROR`。
    Error,
    /// `SO_TYPE`。
    Kind,
    /// `SO_DOMAIN`。
    Domain,
    /// `SO_PROTOCOL`。
    Protocol,
    /// `SO_ACCEPTCONN`。
    Listening,
    /// `SO_REUSEADDR`。
    Reuse,
    /// `IP_RECVERR`: 届かなかった知らせを、相手を決めていなくても受ける。
    Reports,
}

/// 設定の番号の意味。扱わない番号は `None`。
///
/// # 契約
/// - 後: 名前の番号は `SO_*` と `IP_*` の値 @test(sake-linux-core socket::tests::only_known_settings_are_read)
///
/// 篩型で絞らない: 番号はどれでも (ゲストが決める)
#[must_use]
pub const fn setting(level: Level, name: u32) -> Option<Setting> {
    match (level, name) {
        (Level::Socket, 2) => Some(Setting::Reuse),
        (Level::Socket, 3) => Some(Setting::Kind),
        (Level::Socket, 4) => Some(Setting::Error),
        (Level::Socket, 30) => Some(Setting::Listening),
        (Level::Socket, 38) => Some(Setting::Protocol),
        (Level::Socket, 39) => Some(Setting::Domain),
        (Level::Internet, 11) => Some(Setting::Reports),
        _ => None,
    }
}

/// `getsockopt` が書く長さ。呼び手の置き場の長さ `room` と値の 4 バイトの短い方。IPv4 の階層は、4 バイトに
/// 足りない置き場へは 1 バイトに入る値を 1 バイトで書く。
///
/// # 契約
/// - 拒む: `room` が負なら EINVAL
/// - 後: 4 以下 @test(sake-linux-core socket::tests::only_known_settings_are_read)
///
/// 篩型で絞らない: どの値でも
pub fn setting_length(level: Level, room: i32, value: u32) -> Result<usize, Errno> {
    let room = usize::try_from(room).map_err(|_| Errno::Invalid)?;
    if matches!(level, Level::Internet) && (1..4).contains(&room) && value <= 0xff { Ok(1) } else { Ok(room.min(4)) }
}

/// `sockaddr_in` の長さ。
const INTERNET_ADDRESS: usize = 16;

/// `sockaddr_in` の家族・番地 (通信の順)・port。16 バイトより短ければ EINVAL。
fn internet_fields(address: &[u8]) -> Result<(u32, [u8; 4], u16), Errno> {
    let Some(&[low, high, first, second, a, b, c, d]) = address.first_chunk::<8>() else { return Err(Errno::Invalid) };
    if address.len() < INTERNET_ADDRESS {
        return Err(Errno::Invalid);
    }
    Ok((u32::from(u16::from_le_bytes([low, high])), [a, b, c, d], u16::from_be_bytes([first, second])))
}

/// `bind` の `sockaddr_in`。番地と port。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でも、0 番地の `AF_UNSPEC` でもなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
///
/// 篩型で絞らない: バイト列はどれでも (ゲストが決める)
pub fn internet_binding(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET && !(family == UNSPECIFIED && address == [0; 4]) {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// `connect` の `sockaddr_in`。番地と port。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
///
/// 篩型で絞らない: バイト列はどれでも (ゲストが決める)
pub fn internet_peer(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// 伝文の送り先の `sockaddr_in`。`AF_UNSPEC` も受ける。
///
/// # 契約
/// - 拒む: 16 バイトより短ければ EINVAL、AF_INET でも `AF_UNSPEC` でもなければ EAFNOSUPPORT
/// - 後: 番地と port @test(sake-linux-core socket::tests::an_internet_address_reads_back)
///
/// 篩型で絞らない: バイト列はどれでも (ゲストが決める)
pub fn internet_destination(address: &[u8]) -> Result<([u8; 4], u16), Errno> {
    let (family, address, port) = internet_fields(address)?;
    if family != INTERNET && family != UNSPECIFIED {
        return Err(Errno::FamilyNotSupported);
    }
    Ok((address, port))
}

/// `connect` の番地が、相手を外す `AF_UNSPEC` か。
///
/// # 契約
/// - 後: 2 バイトに満たなければ `false` @test(sake-linux-core socket::tests::an_internet_address_reads_back)
///
/// 篩型で絞らない: バイト列はどれでも
#[must_use]
pub const fn unspecified(address: &[u8]) -> bool {
    matches!(address, [0, 0, ..])
}

/// `getsockname` の返す `sockaddr_in`。
///
/// # 契約
/// - 後: [`internet_binding`] で読める 16 バイト @test(sake-linux-core socket::tests::an_internet_address_reads_back)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn internet_address((address, port): ([u8; 4], u16)) -> [u8; 16] {
    let [a, b, c, d] = address;
    let [first, second] = port.to_be_bytes();
    [2, 0, first, second, a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// `socket` の引数を決める。AF_UNIX なら作るソケット、Linux にはあるほかの家族なら `None`。
///
/// # 契約
/// - 拒む: 知らない旗か種類の数を超える種類なら EINVAL、家族の数を超える家族なら EAFNOSUPPORT、AF_UNIX ではプロトコルが 0 と
///   AF_UNIX の他なら EPROTONOSUPPORT、知らない種類なら ESOCKTNOSUPPORT
/// - 後: 種類と旗 @test(sake-linux-core socket::tests::the_type_carries_the_flags) @test(processes_behave_like_linux)
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
pub const fn made(asked: Asked) -> Result<Option<Made>, Errno> {
    let flags = asked.kind & !KIND;
    if !known_flags(asked.kind) {
        return Err(Errno::Invalid);
    }
    if asked.domain >= FAMILIES {
        return Err(Errno::FamilyNotSupported);
    }
    if asked.kind & KIND >= KINDS {
        return Err(Errno::Invalid);
    }
    if asked.domain != LOCAL {
        return Ok(None);
    }
    if asked.protocol != 0 && asked.protocol != LOCAL {
        return Err(Errno::ProtocolNotSupported);
    }
    let kind = match asked.kind & KIND {
        STREAM => Kind::Stream,
        DATAGRAM | RAW => Kind::Datagram,
        PACKET => Kind::Packet,
        _ => return Err(Errno::KindNotSupported),
    };
    Ok(Some(Made { kind, close_on_exec: flags & CLOSE_ON_EXEC != 0, nonblocking: flags & NONBLOCK != 0 }))
}

/// 相手の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name<'a> {
    /// ファイルの名前 (終わりの 0 より前)。
    Path(&'a [u8]),
    /// ファイルの無い名前 (先頭が 0)。
    Abstract(&'a [u8]),
}

/// `connect` の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer<'a> {
    /// 相手を外す (伝文のソケットに `AF_UNSPEC`)。
    Nobody,
    /// 名前の指す相手。
    Named(Name<'a>),
}

/// `kind` のソケットに渡した `connect` の番地のバイト列 `address` の行き先。
///
/// # 契約
/// - 拒む: 伝文のソケットで種類の 2 バイトも無ければ EINVAL、他は [`name`] と同じ
/// - 後: 伝文のソケットの `AF_UNSPEC` は相手を外す @test(sake-linux-core socket::tests::only_a_datagram_socket_forgets_its_peer)
///
/// 篩型で絞らない: 切れ端はどの長さでも (確かめてから読む)
pub fn peer(kind: Kind, address: &[u8]) -> Result<Peer<'_>, Errno> {
    let Some((family, _)) = address.split_first_chunk::<2>() else { return Err(Errno::Invalid) };
    if kind == Kind::Datagram && u32::from(u16::from_le_bytes(*family)) == UNSPECIFIED {
        return Ok(Peer::Nobody);
    }
    name(address).map(Peer::Named)
}

/// `accept4` の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepting {
    /// exec で閉じる。
    pub close_on_exec: bool,
    /// 待たない。
    pub nonblocking: bool,
}

/// `accept4` の旗を読む。知らない旗があれば `None`。
///
/// # 契約
/// - 後: SOCK_CLOEXEC と SOCK_NONBLOCK だけを読む @test(sake-linux-core socket::tests::the_type_carries_the_flags)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn accepting(flags: u32) -> Option<Accepting> {
    if flags & !(NONBLOCK | CLOSE_ON_EXEC) != 0 {
        return None;
    }
    Some(Accepting { close_on_exec: flags & CLOSE_ON_EXEC != 0, nonblocking: flags & NONBLOCK != 0 })
}

/// `send`・`recv` の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// 読んだことにしない。
    pub peek: bool,
    /// この呼び出しは待たない。
    pub nonblocking: bool,
    /// SIGPIPE を送らない。
    pub quiet: bool,
    /// 切り詰めても全体の長さを答える (伝文のソケットだけ)。
    pub whole: bool,
}

/// MSG_PEEK。
const PEEK: u32 = 2;
/// MSG_TRUNC。
const TRUNCATE: u32 = 0x20;
/// MSG_DONTWAIT。
const DONT_WAIT: u32 = 0x40;
/// MSG_NOSIGNAL。
const NO_SIGNAL: u32 = 0x4000;
/// MSG_MORE (AF_UNIX では何も変えない)。
const MORE: u32 = 0x8000;

/// `send`・`recv` の旗を読む。他の旗があれば `None`。
///
/// # 契約
/// - 後: 読むのは MSG_PEEK・MSG_TRUNC・MSG_DONTWAIT・MSG_NOSIGNAL で、MSG_MORE は何も変えない @test(sake-linux-core socket::tests::the_type_carries_the_flags)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn message(flags: u32) -> Option<Message> {
    if flags & !(PEEK | TRUNCATE | DONT_WAIT | NO_SIGNAL | MORE) != 0 {
        return None;
    }
    Some(Message { peek: flags & PEEK != 0, nonblocking: flags & DONT_WAIT != 0, quiet: flags & NO_SIGNAL != 0, whole: flags & TRUNCATE != 0 })
}

/// `bind` の番地の指す名前。`None` は、使っていない名前を選ぶ。
///
/// # 契約
/// - 拒む: 種類だけでなく、[`name`] が断る番地なら EINVAL
/// - 後: 種類の 2 バイトだけの AF_UNIX なら `None` @test(sake-linux-core socket::tests::a_name_ends_at_the_first_nul)
///
/// 篩型で絞らない: 切れ端はどの長さでも
pub fn binding(address: &[u8]) -> Result<Option<Name<'_>>, Errno> {
    let local = u16::try_from(LOCAL).map_err(|_| Errno::Invalid)?.to_le_bytes();
    if address == local { Ok(None) } else { name(address).map(Some) }
}

/// `sockaddr_un` のバイト列 `address` の指す名前。
///
/// # 契約
/// - 拒む: 種類の後に何も無いか、長さが `sockaddr_un` を超えるか、種類が AF_UNIX でなければ EINVAL
/// - 後: 先頭が 0 ならその後ろの全部、他は最初の 0 の前まで @test(sake-linux-core socket::tests::a_name_ends_at_the_first_nul)
///
/// 篩型で絞らない: 切れ端はどの長さでも (確かめてから読む)
pub fn name(address: &[u8]) -> Result<Name<'_>, Errno> {
    let limit = usize::try_from(ADDRESS_LIMIT).map_err(|_| Errno::Invalid)?;
    let Some((family, rest)) = address.split_first_chunk::<2>() else { return Err(Errno::Invalid) };
    if address.len() > limit || u32::from(u16::from_le_bytes(*family)) != LOCAL {
        return Err(Errno::Invalid);
    }
    match rest.split_first() {
        None => Err(Errno::Invalid),
        Some((0, abstracted)) => Ok(Name::Abstract(abstracted)),
        Some(_) => {
            let mut length = 0_usize;
            for byte in rest {
                if *byte == 0 {
                    break;
                }
                length = length.saturating_add(1);
            }
            Ok(Name::Path(rest.split_at(length).0))
        }
    }
}

#[cfg(test)]
mod tests;
