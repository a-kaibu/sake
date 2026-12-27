//! ソケットの種類・引数の決め方・設定の答えと、開いているソケットの表 (ws2_32)。
//!
//! Windows 実機 (guest/sockopen.golden・sockend.golden) で測った規則:
//! - closesocket は、覚えのある番号なら覚えを消してハンドルを閉じる。CloseHandle で先に閉じた番号も、覚えが残っているので一度だけ
//!   成功する。下位の 2 ビットを立てた番号は、覚えが無くてもハンドルがソケットなので閉じて成功し、元の番号の覚えは残る。
//! - 最後の WSACleanup は全ての覚えを消す。ハンドルは残り、CloseHandle で閉じられるが、もうソケットとしては使えない。
//! - TCP_NODELAY は一バイトの値で、読むと 1 バイトだけを書いて長さを 1 にする。UDP のソケットは WSAEINVAL で、読むなら長さを 0 に
//!   する。長さ 0 の入れ物は WSAEFAULT。
//! - SO_TYPE と SO_ERROR は 4 バイトの値で、足りない長さは WSAEFAULT で変えず、長すぎる長さは 4 にする。

use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// AF_INET。
const AF_INET: u32 = 2;
/// AF_INET6。
const AF_INET6: u32 = 23;
/// SOCK_STREAM。
const SOCK_STREAM: u32 = 1;
/// SOCK_DGRAM。
const SOCK_DGRAM: u32 = 2;
/// IPPROTO_TCP (TCP の設定の段でもある)。
const IPPROTO_TCP: u32 = 6;
/// IPPROTO_UDP。
const IPPROTO_UDP: u32 = 17;
/// SOL_SOCKET。
const SOL_SOCKET: u32 = 0xFFFF;
/// SO_ERROR。
const SO_ERROR: u32 = 0x1007;
/// SO_TYPE。
const SO_TYPE: u32 = 0x1008;
/// TCP_NODELAY。
const TCP_NODELAY: u32 = 1;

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

/// 一つのソケットの覚え。`H` はハンドルの番号。
#[derive(Clone, Copy, Debug, Save)]
pub struct Socket<H> {
    /// 作ったときのハンドルの番号。
    #[save(1)]
    handle: H,
    /// 種類。
    #[save(2)]
    pub kind: Kind,
    /// 待たない (FIONBIO)。
    #[save(3)]
    pub nonblocking: bool,
    /// 番地の家族。
    #[save(4, absent = Family::default())]
    pub family: Family,
}

/// ある番号のハンドルがいま指している物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held<K> {
    /// 何も指していない。
    Nothing,
    /// ソケットでない物。
    Other,
    /// 通し番号 `K` のソケット。
    Socket(K),
}

/// 番号をソケットとして引いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup<K> {
    /// 開いているソケット。
    Open(K),
    /// 覚えは残るが、ハンドルは閉じてある。
    Closed(K),
    /// 覚えは残るが、閉じた後で別の物が同じ番号を使っている。
    Reused,
    /// 覚えのある番号ではないが、ハンドルは覚えのあるソケットを指す (下位の 2 ビットを立てた番号)。
    Alias,
    /// ソケットでない。
    Unknown,
}

/// closesocket がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// 成功。
    Closed {
        /// ハンドルも閉じる。
        remove_handle: bool,
    },
    /// 閉じた後で別の物が同じ番号を使っている (Windows で測っていない)。
    Reused,
    /// ソケットでない。
    NotSocket,
}

/// 開いているソケットの覚え。`K` は通し番号 (ハンドルの番号は使い回すので、別の番号で引く)。
#[derive(Debug, Save)]
pub struct Sockets<H, K: Ord> {
    #[save(1)]
    entries: BTreeMap<K, Socket<H>>,
    #[save(2)]
    next: u32,
}

impl<H, K: Ord> Default for Sockets<H, K> {
    fn default() -> Self {
        Self { entries: BTreeMap::new(), next: 0 }
    }
}

impl<H: Copy + PartialEq, K: Copy + Ord> Sockets<H, K> {
    /// 次に作るソケットの通し番号。
    ///
    /// # 契約
    /// - 拒む: 番号を使い切っていれば `None`
    /// - 後: まだ使っていない番号 @test(sake_net_core socket::tests::the_table_matches_the_model)
    #[must_use]
    pub fn serial(&self) -> Option<u32> {
        self.next.checked_add(1).map(|_| self.next)
    }

    /// 通し番号 `key` ([`Self::serial`] の番号から作る) の、ハンドル `handle` のソケットを覚える。
    ///
    /// # 契約
    /// - 後: 覚えが一つ増え、次の通し番号が一つ進む。同じ番号の前の覚え (CloseHandle で閉じたソケット) は消える (guest/winbind.golden の closed by CloseHandle) @test(sake_net_core socket::tests::the_table_matches_the_model)
    pub fn add(&mut self, key: K, handle: H, (kind, family): (Kind, Family)) {
        let stale = self.entries.iter().find(|(_, socket)| socket.handle == handle).map(|(old, _)| *old);
        if let Some(old) = stale {
            self.entries.remove(&old);
        }
        self.entries.insert(key, Socket { handle, kind, nonblocking: false, family });
        self.next = self.next.saturating_add(1);
    }

    /// 番号 `handle` をソケットとして引く。`held` はハンドルの表でその番号が指す物。
    ///
    /// # 契約
    /// - 後: [`Lookup`] の分け方 @test(sake_net_core socket::tests::the_table_matches_the_model)
    #[must_use]
    pub fn lookup(&self, handle: H, held: Held<K>) -> Lookup<K> {
        let remembered = self.entries.iter().find(|(_, socket)| socket.handle == handle).map(|(key, _)| *key);
        match (remembered, held) {
            (Some(key), Held::Socket(live)) if key == live => Lookup::Open(key),
            (Some(key), Held::Nothing) => Lookup::Closed(key),
            (Some(_), _) => Lookup::Reused,
            (None, Held::Socket(live)) if self.entries.contains_key(&live) => Lookup::Alias,
            (None, _) => Lookup::Unknown,
        }
    }

    /// 番号 `handle` を closesocket する。
    ///
    /// # 契約
    /// - 後: モジュールの説明の規則で覚えを消し、ハンドルも閉じるかを答える @test(sake_net_core socket::tests::the_table_matches_the_model)
    pub fn close(&mut self, handle: H, held: Held<K>) -> Close {
        match self.lookup(handle, held) {
            Lookup::Open(key) => {
                self.entries.remove(&key);
                Close::Closed { remove_handle: true }
            }
            Lookup::Closed(key) => {
                self.entries.remove(&key);
                Close::Closed { remove_handle: false }
            }
            Lookup::Alias => Close::Closed { remove_handle: true },
            Lookup::Reused => Close::Reused,
            Lookup::Unknown => Close::NotSocket,
        }
    }

    /// 通し番号 `key` のソケットの覚え。
    pub fn get_mut(&mut self, key: K) -> Option<&mut Socket<H>> {
        self.entries.get_mut(&key)
    }

    /// 全ての覚えを消す (最後の WSACleanup)。
    ///
    /// # 契約
    /// - 後: 覚えが無い @test(sake_net_core socket::tests::the_table_matches_the_model)
    pub fn forget(&mut self) {
        self.entries.clear();
    }
}
