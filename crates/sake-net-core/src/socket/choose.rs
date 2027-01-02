//! socket() の引数の選び分けと、オプションの読み方。

use sake_save::Save;
use super::{AF_INET, AF_INET6, AF_UNSPEC, IPPROTO_TCP, IPPROTO_UDP, SOCK_ANY, SOCK_DGRAM, SOCK_RAW, SOCK_STREAM, SOL_SOCKET, SO_ERROR, SO_TYPE, TCP_NODELAY};

/// ソケットの関数が拒む理由。番号への訳は ws2_32 が行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// WSAEINVAL。
    Invalid,
    /// WSAEFAULT。
    Fault,
    /// WSAEAFNOSUPPORT。
    FamilyNotSupported,
    /// WSAEPROTONOSUPPORT。
    ProtocolNotSupported,
    /// WSAESOCKTNOSUPPORT。
    KindNotSupported,
}

/// ソケットの種類と、種類ごとの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// SOCK_STREAM (TCP)。
    Stream {
        /// TCP_NODELAY。
        nodelay: bool,
    },
    /// SOCK_DGRAM (UDP)。
    Datagram,
}

/// ソケットの番地の家族。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Family {
    /// AF_INET。
    #[default]
    Inet,
    /// AF_INET6。
    Inet6,
}

impl Family {
    /// `socket` の家族の番号の家族。番地の家族でなければ AF_INET と数える ([`choose`] が先に断る)。
    #[must_use]
    pub const fn of(number: u32) -> Family {
        if number == AF_INET6 { Family::Inet6 } else { Family::Inet }
    }
}

/// `socket` の引数を決めた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 作るソケット。
    Make(Kind),
    /// この理由で INVALID_SOCKET。
    Refuse(Refusal),
    /// 測っていない組合せ。
    Unmeasured,
}

/// `socket` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// アドレスの家族。
    pub family: u32,
    /// 種類。
    pub kind: u32,
    /// 手順。
    pub protocol: u32,
}

/// `asked` のソケット。確かめる順は、家族も手順も指定しないこと、種類、家族、手順 (guest/wsasocket.golden)。
///
/// # 契約
/// - 後: 作るのは AF_INET・AF_INET6・手順を指定した AF_UNSPEC の TCP と UDP だけ。測った誤りはその理由、生のソケットと AF_UNIX と
///   他の組合せは測っていない @kani(socket_choices) @test(sake::guests wsasocket::the_default_host_matches_windows)
#[must_use]
pub const fn choose(asked: Asked) -> Choice {
    let Asked { family, kind, protocol } = asked;
    if family == AF_UNSPEC && protocol == 0 {
        return if kind <= SOCK_STREAM { Choice::Refuse(Refusal::Invalid) } else { Choice::Unmeasured };
    }
    if kind > SOCK_RAW {
        return Choice::Refuse(Refusal::KindNotSupported);
    }
    match family {
        AF_UNSPEC | AF_INET | AF_INET6 => {}
        77 | 99 | u32::MAX => return Choice::Refuse(Refusal::FamilyNotSupported),
        _ => return Choice::Unmeasured,
    }
    match (kind, protocol) {
        (SOCK_ANY | SOCK_STREAM, 0 | IPPROTO_TCP) => Choice::Make(Kind::Stream { nodelay: false }),
        (SOCK_ANY, IPPROTO_UDP) | (SOCK_DGRAM, 0 | IPPROTO_UDP) => Choice::Make(Kind::Datagram),
        (SOCK_STREAM, IPPROTO_UDP | 99 | u32::MAX) | (SOCK_DGRAM, IPPROTO_TCP | 99) => Choice::Refuse(Refusal::ProtocolNotSupported),
        _ => Choice::Unmeasured,
    }
}

/// ソケットを作ったときに決まる、ハンドルを子のプロセスが継ぐか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Inheritance {
    /// 継ぐ (`socket` の作るもの)。
    Inherited,
    /// 継がない。
    Kept,
}

/// WSA_FLAG_OVERLAPPED。
pub const OVERLAPPED: u32 = 0x01;
/// WSA_FLAG_MULTIPOINT_C_LEAF。
const C_LEAF: u32 = 0x04;
/// WSA_FLAG_MULTIPOINT_D_LEAF。
const D_LEAF: u32 = 0x10;
/// WSA_FLAG_NO_HANDLE_INHERIT。
const NO_INHERIT: u32 = 0x80;
/// WSA_FLAG_REGISTERED_IO (作ったハンドルは継がない)。
const REGISTERED_IO: u32 = 0x100;

/// `WSASocket` の旗 `flags` で `kind` のソケットを作るときの継ぎ方。多点通信の葉の旗は UDP だけが受ける。
///
/// # 契約
/// - 拒む: 受けない旗があれば `None`
/// - 後: 継がない旗か登録 I/O の旗があれば継がない @test(sake-net-core socket::flag_tests::flags_are_taken_bit_by_bit)
#[must_use]
pub const fn flagged(flags: u32, kind: Kind) -> Option<Inheritance> {
    let leaves = match kind {
        Kind::Datagram => C_LEAF | D_LEAF,
        Kind::Stream { .. } => 0,
    };
    if flags & !(OVERLAPPED | NO_INHERIT | REGISTERED_IO | leaves) != 0 {
        return None;
    }
    Some(if flags & (NO_INHERIT | REGISTERED_IO) != 0 { Inheritance::Kept } else { Inheritance::Inherited })
}

/// 扱う設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketOption {
    /// TCP_NODELAY。
    NoDelay,
    /// SO_TYPE。
    Type,
    /// SO_ERROR。
    Error,
}

/// 設定の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// 段。
    pub level: u32,
    /// 段の中の番号。
    pub name: u32,
}

/// 名前 `named` の設定。
///
/// # 契約
/// - 拒む: 測っていない設定は `None`
/// - 後: 段と番号の組の設定 @kani(option_answers)
#[must_use]
pub const fn option_of(named: Named) -> Option<SocketOption> {
    match (named.level, named.name) {
        (IPPROTO_TCP, TCP_NODELAY) => Some(SocketOption::NoDelay),
        (SOL_SOCKET, SO_TYPE) => Some(SocketOption::Type),
        (SOL_SOCKET, SO_ERROR) => Some(SocketOption::Error),
        _ => None,
    }
}

/// 設定を読む答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    /// 1 バイトの値。
    Byte(u8),
    /// 4 バイトの値。
    Word(u32),
    /// 拒む理由と、書き直す長さ (`None` なら長さは変えない)。
    Refused(Refusal, Option<u32>),
}

/// 種類 `kind` のソケットの設定 `option` を、長さ `length` の入れ物へ読む答え。
///
/// # 契約
/// - 後: モジュールの説明の規則。SO_ERROR は、sake のソケットに遅れて届く失敗が無いので 0 @kani(option_answers) @test(sake::guests sockopen::the_default_host_matches_windows) @test(sake::guests sockend::the_default_host_matches_windows)
#[must_use]
pub const fn got(kind: Kind, option: SocketOption, length: u32) -> Got {
    match (option, kind) {
        (SocketOption::NoDelay, Kind::Datagram) => Got::Refused(Refusal::Invalid, Some(0)),
        (SocketOption::NoDelay, Kind::Stream { .. }) if length == 0 => Got::Refused(Refusal::Fault, None),
        (SocketOption::NoDelay, Kind::Stream { nodelay }) => Got::Byte(if nodelay { 1 } else { 0 }),
        (SocketOption::Type | SocketOption::Error, _) if length < 4 => Got::Refused(Refusal::Fault, None),
        (SocketOption::Type, Kind::Stream { .. }) => Got::Word(SOCK_STREAM),
        (SocketOption::Type, Kind::Datagram) => Got::Word(SOCK_DGRAM),
        (SocketOption::Error, _) => Got::Word(0),
    }
}
