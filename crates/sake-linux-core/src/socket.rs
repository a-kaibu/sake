//! ソケットの呼び出しの引数の判断 (Linux の `__sys_socket`・`unix_create`・`unix_mkname`)。

mod address;
mod control;
mod tcp;
pub use self::tcp::TcpSetting;
pub use self::control::{ancillary, control_length, descriptors_fitting, rights, Ancillary, Sender, MOST_CARRIED};
pub use self::address::{internet_binding, internet_peer, internet_destination, unspecified, internet_address};
mod names;
pub use self::names::{Name, Peer, peer, Accepting, accepting, Message, message, Receiving, receiving, binding, name};
use crate::errno::Errno;
use sake_num::{Absent, OrAbsent as _};

/// AF_UNIX。
pub const LOCAL: u32 = 1;
/// AF_INET。
pub const INTERNET: u32 = 2;
/// AF_INET6。この機械は `ipv6.disable=1` で起こした Linux と同じで、この家族を持たない。
const INTERNET6: u32 = 10;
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
#[must_use]
pub const fn known_flags(kind: u32) -> bool {
    kind & !(KIND | NONBLOCK | CLOSE_ON_EXEC) == 0
}

/// `AF_NETLINK` の `socket`。経路の口なら `SOCK_RAW` かと作るソケット、他の口は `None`。
///
/// # 契約
/// - 拒む: 知らない旗なら EINVAL、生と伝文の他の種類は ESOCKTNOSUPPORT、プロトコルが口の数を超えれば EPROTONOSUPPORT
/// - 後: 種類と旗 @test(sake-linux-core socket::tests::a_route_socket_is_decided_by_type_and_protocol)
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
    /// `SOL_TCP`。
    Tcp,
}

/// 階層の番号の意味。扱わない番号は `None`。
///
/// # 契約
/// - 後: 番号は `SOL_*` の値 @test(sake-linux-core socket::tests::only_known_settings_are_read)
#[must_use]
pub const fn level(number: u32) -> Option<Level> {
    match number {
        0 => Some(Level::Internet),
        1 => Some(Level::Socket),
        6 => Some(Level::Tcp),
        _ => None,
    }
}

/// `AF_INET` の `kind` のソケットにとって、階層 `number` がよそのものか (自分は IP・SOCKET と、流れの TCP か伝文の UDP)。
///
/// # 契約
/// - 後: 自分の三つの階層の他は真 @test(a_socket_owns_three_levels)
#[must_use]
pub const fn foreign_level(kind: Kind, number: u32) -> bool {
    let own = match kind {
        Kind::Stream => 6,
        Kind::Datagram => 17,
        Kind::Packet => return false,
    };
    number != 0 && number != 1 && number != own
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
    /// `SO_KEEPALIVE`。
    KeepAlive,
    /// `IP_RECVERR`: 届かなかった知らせを、相手を決めていなくても受ける。
    Reports,
    /// `SO_PEERCRED`。
    Peer,
    /// TCP の階層の設定。
    Tcp(TcpSetting),
}

/// 設定の番号の意味。扱わない番号は `None`。
///
/// # 契約
/// - 後: 名前の番号は `SO_*` と `IP_*` の値 @test(sake-linux-core socket::tests::only_known_settings_are_read)
#[must_use]
pub const fn setting(level: Level, name: u32) -> Option<Setting> {
    match (level, name) {
        (Level::Socket, 2) => Some(Setting::Reuse),
        (Level::Socket, 9) => Some(Setting::KeepAlive),
        (Level::Socket, 17) => Some(Setting::Peer),
        (Level::Socket, 3) => Some(Setting::Kind),
        (Level::Socket, 4) => Some(Setting::Error),
        (Level::Socket, 30) => Some(Setting::Listening),
        (Level::Socket, 38) => Some(Setting::Protocol),
        (Level::Socket, 39) => Some(Setting::Domain),
        (Level::Internet, 11) => Some(Setting::Reports),
        (Level::Tcp, _) => match TcpSetting::named(name) {
            Some(setting) => Some(Setting::Tcp(setting)),
            None => None,
        },
        _ => None,
    }
}

/// 相手の資格 `struct ucred` のバイト列。`process`・`user`・`group` の順で、相手が無ければ番号 0 と、無い利用者とグループ (-1)。
///
/// # 契約
/// - 後: 12 バイト @test(a_peer_without_credentials_is_nobody)
pub fn peer_record(peer: Option<(u32, u32, u32)>) -> [u8; 12] {
    let (process, user, group) = peer.absent(Absent::NotFound, (0, u32::MAX, u32::MAX));
    let mut record = [0; 12];
    for (slot, byte) in record.iter_mut().zip([process, user, group].into_iter().flat_map(u32::to_le_bytes)) {
        *slot = byte;
    }
    record
}

/// `SO_PEERCRED` が書く長さ。呼び手の置き場の長さ `room` と 12 の短い方。
///
/// # 契約
/// - 拒む: 長さが負なら EINVAL
/// - 後: 12 以下 @test(the_peer_record_is_cut_to_the_room)
pub fn peer_length(room: i32) -> Result<usize, Errno> {
    usize::try_from(room).map(|room| room.min(12)).map_err(|_| Errno::Invalid)
}

/// `getsockopt` が書く長さ。呼び手の置き場の長さ `room` と値の 4 バイトの短い方。IPv4 の階層は、4 バイトに
/// 足りない置き場へは 1 バイトに入る値を 1 バイトで書く。
///
/// # 契約
/// - 拒む: `room` が負なら EINVAL
/// - 後: 4 以下 @test(sake-linux-core socket::tests::only_known_settings_are_read)
pub fn setting_length(level: Level, room: i32, value: u32) -> Result<usize, Errno> {
    let room = usize::try_from(room).map_err(|_| Errno::Invalid)?;
    if matches!(level, Level::Internet) && (1..4).contains(&room) && value <= 0xff { Ok(1) } else { Ok(room.min(4)) }
}

/// `socket` の引数を決める。AF_UNIX なら作るソケット、Linux にはあるほかの家族なら `None`。
///
/// # 契約
/// - 拒む: 知らない旗か種類の数を超える種類なら EINVAL、家族の数を超える家族と無い家族 (AF_INET6) なら EAFNOSUPPORT、AF_UNIX ではプロトコルが 0 と
///   AF_UNIX の他なら EPROTONOSUPPORT、知らない種類なら ESOCKTNOSUPPORT
/// - 後: 種類と旗 @test(sake-linux-core socket::tests::the_type_carries_the_flags) @test(processes_behave_like_linux)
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
    if asked.domain == INTERNET6 {
        return Err(Errno::FamilyNotSupported);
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

#[cfg(test)]
mod tests;
