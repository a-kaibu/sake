//! socket() の引数の選び分けと、オプションの読み方。

use sake_save::Save;
use super::{AF_INET, AF_INET6, IPPROTO_TCP, IPPROTO_UDP, SOCK_DGRAM, SOCK_STREAM, SOL_SOCKET, SO_ERROR, SO_TYPE, TCP_NODELAY};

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
    #[save(1)]
    Stream {
        /// TCP_NODELAY。
        #[save(1)]
        nodelay: bool,
    },
    /// SOCK_DGRAM (UDP)。
    #[save(2)]
    Datagram,
}

/// ソケットの番地の家族。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Family {
    /// AF_INET。
    #[default]
    #[save(1)]
    Inet,
    /// AF_INET6。
    #[save(2)]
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

/// `asked` のソケット。
///
/// # 契約
/// - 後: AF_INET と AF_INET6 の、SOCK_STREAM と手順 0・TCP、SOCK_DGRAM と手順 0・UDP は作る。測った誤り (guest/sockopen.golden の bad.*・unspecified*) はその理由、他は測っていない @kani(socket_choices) @test(sake::guests sockopen::the_default_host_matches_windows)
#[must_use]
pub const fn choose(asked: Asked) -> Choice {
    let Asked { family, kind, protocol } = asked;
    match family {
        AF_INET | AF_INET6 => {}
        0 if protocol == 0 && kind <= SOCK_STREAM => return Choice::Refuse(Refusal::Invalid),
        77 if kind == SOCK_STREAM && protocol == 0 => return Choice::Refuse(Refusal::FamilyNotSupported),
        _ => return Choice::Unmeasured,
    }
    match (kind, protocol) {
        (SOCK_STREAM, 0 | IPPROTO_TCP) => Choice::Make(Kind::Stream { nodelay: false }),
        (SOCK_DGRAM, 0 | IPPROTO_UDP) => Choice::Make(Kind::Datagram),
        (SOCK_STREAM, IPPROTO_UDP) => Choice::Refuse(Refusal::ProtocolNotSupported),
        (77, 0) => Choice::Refuse(Refusal::KindNotSupported),
        _ => Choice::Unmeasured,
    }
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
