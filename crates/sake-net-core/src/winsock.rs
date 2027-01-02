//! Windows の機械の中の通信: どのソケットがどの番地と port を持ち、待ち受けているか。
//!
//! 表は機械に一つで、全てのプロセスのソケットが同じ port を取り合う。`O` はソケットの持ち主 (プロセスと通し番号) の名前。
//! Windows 実機 (guest/winbind.golden) で測った規則:
//! - 番地と port が同じ二つは、運び方が同じなら持てない。0.0.0.0 と決まった番地は別々に持てる。
//! - 番地を持ったソケットの二度目の bind と、番地を持たないソケットの listen は断る。listen は何度呼んでも成功する。
//! - UDP のソケットは待ち受けられない。
//! - 持てる番地は 127.0.0.0/8 と 0.0.0.0 だけ。
//! - 閉じたソケットの番地と port は、すぐ次のソケットが持てる。CloseHandle で閉じても同じ。
//!
//! つながった流れの規則は [`stream`]、UDP の規則は [`datagram`]、機械の外との通信は [`outside`]、名前を引く規則は [`resolve`] にある。

use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

use crate::inet::streams::Streams;
use crate::inet::{Claim, Group, Endpoint, Ports, Right, Stack, Taken, Transport};

pub mod datagram;
pub mod network;
pub mod watching;
pub mod outside;
pub mod resolve;
pub mod select;
pub mod stream;

#[cfg(test)]
mod tests;

/// 通信の関数が拒む理由。番号への訳は ws2_32 が行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// WSAEINVAL。
    Invalid,
    /// WSAEADDRINUSE。
    AddressInUse,
    /// WSAEADDRNOTAVAIL。
    AddressNotAvailable,
    /// WSAEOPNOTSUPP。
    OperationNotSupported,
    /// WSAEWOULDBLOCK。
    WouldBlock,
    /// WSAEALREADY。
    AlreadyConnecting,
    /// WSAEISCONN。
    AlreadyConnected,
    /// WSAENOTCONN。
    NotConnected,
    /// WSAESHUTDOWN。
    Shutdown,
    /// WSAECONNABORTED。
    Aborted,
    /// WSAECONNRESET。
    Reset,
    /// WSAEMSGSIZE。
    MessageTooLong,
    /// WSAEACCES。
    Forbidden,
    /// WSAENETUNREACH。
    NetworkUnreachable,
}

/// `bind` を断る理由。
const fn refused(taken: Taken) -> Denied {
    match taken {
        Taken::InUse => Denied::AddressInUse,
        // Windows には特権の要る port が無い。
        Taken::NotHere | Taken::Denied => Denied::AddressNotAvailable,
        Taken::Bound => Denied::Invalid,
    }
}

/// sockaddr_in の大きさ。
pub const NAME: usize = 16;

/// sockaddr_in の中身を、家族と番地と port に分ける。
///
/// # 契約
/// - 後: [`written`] の逆 @test(sake-net-core winsock::tests::a_name_comes_back)
#[must_use]
pub const fn read(name: [u8; NAME]) -> (u16, Endpoint) {
    let [family_low, family_high, port_high, port_low, first, second, third, fourth, ..] = name;
    (u16::from_le_bytes([family_low, family_high]), Endpoint { address: [first, second, third, fourth], port: u16::from_be_bytes([port_high, port_low]) })
}

/// AF_INET の番地と port `name` の sockaddr_in。後ろの 8 バイトは 0。
///
/// # 契約
/// - 後: 家族は 2、port は大きい桁が先 @test(sake-net-core winsock::tests::a_name_comes_back)
#[must_use]
pub const fn written(name: Endpoint) -> [u8; NAME] {
    let [port_high, port_low] = name.port.to_be_bytes();
    let [first, second, third, fourth] = name.address;
    [2, 0, port_high, port_low, first, second, third, fourth, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// 機械に一つの通信の表。
#[derive(Debug, Save)]
pub struct Machine<O: Ord> {
    ports: Ports,
    /// つながった流れ。
    streams: Streams,
    /// つながった端の番地と閉じ方。
    sides: BTreeMap<u64, stream::Side>,
    /// 待ち受けの列。
    queues: BTreeMap<u64, stream::Queue>,
    /// 断られる途中か断られた、待たない接続が、断られる時刻 (ナノ秒)。
    refusals: BTreeMap<u64, u64>,
    /// 失敗する理由。無ければ断られる。
    reasons: BTreeMap<u64, stream::Failure>,
    /// UDP のソケットの受け口。
    mailboxes: BTreeMap<u64, datagram::Mailbox>,
    /// 外との通信。
    outside: outside::Outside,
    /// 表に載せたソケットの番号。
    numbers: BTreeMap<O, u64>,
    /// 次の番号。
    next: u64,
    /// ソケットごとの network event の記録。
    records: BTreeMap<u64, network::Record>,
    /// `WSAEventSelect` を呼んだ UDP のソケット (いつでも書ける)。
    datagrams: BTreeSet<u64>,
    /// 断られる時刻のタイマを頼んだソケットと、そのタイマ。
    alarms: BTreeMap<u64, Option<kome::TimerId>>,
    /// kome の持ち主に頼むこと。
    effects: Vec<watching::Effect>,
    /// 最後に記録を進めた時刻 (ナノ秒)。
    clock: u64,
}

impl<O: Ord> Default for Machine<O> {
    fn default() -> Self {
        Machine {
            ports: Ports::of(Stack::Windows),
            streams: Streams::default(),
            sides: BTreeMap::new(),
            queues: BTreeMap::new(),
            refusals: BTreeMap::new(),
            reasons: BTreeMap::new(),
            mailboxes: BTreeMap::new(),
            outside: outside::Outside::default(),
            numbers: BTreeMap::new(),
            next: 0,
            records: BTreeMap::new(),
            datagrams: BTreeSet::new(),
            alarms: BTreeMap::new(),
            effects: Vec::new(),
            clock: 0,
        }
    }
}

impl<O: Copy + Ord> Machine<O> {
    /// ソケット `owner` に番地と port を持たせる (`bind`)。
    ///
    /// # 契約
    /// - 拒む: この機械の番地でなければ `AddressNotAvailable`、持っていれば `Invalid`、他が持つ番地と port なら `AddressInUse`
    /// - 後: port が 0 なら 49152 からの空いた port @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    /// - 失敗: 変えうる self — 使った番号が進む
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn bind(&mut self, owner: O, transport: Transport, wanted: Endpoint) -> Result<(), Denied> {
        let number = match self.numbers.get(&owner) {
            Some(&number) if self.ports.endpoint(number).port != 0 => return Err(Denied::Invalid),
            Some(&number) => number,
            None => self.fresh(),
        };
        let claim = Claim { transport, wanted, reuse: false, group: Group::Alone };
        self.ports.bind(number, claim, Right::Privileged).map_err(refused)?;
        self.numbers.insert(owner, number);
        Ok(())
    }

    /// ソケット `owner` の番号。無ければ振る。
    fn numbered(&mut self, owner: O) -> u64 {
        if let Some(&number) = self.numbers.get(&owner) {
            return number;
        }
        let number = self.fresh();
        self.numbers.insert(owner, number);
        number
    }

    /// 使っていない番号。
    const fn fresh(&mut self) -> u64 {
        let number = self.next;
        self.next = number.saturating_add(1);
        number
    }

    /// ソケット `owner` の持つ番地と port (`getsockname`)。持っていなければ `None`。
    #[must_use]
    pub fn name(&self, owner: O) -> Option<Endpoint> {
        let number = *self.numbers.get(&owner)?;
        let endpoint = match self.sides.get(&number) {
            Some(side) => side.local,
            None => self.local(number),
        };
        (endpoint.port != 0).then_some(endpoint)
    }

    /// ソケット `owner` を閉じる。待ち受けなら、列の接続は切断される。
    ///
    /// # 契約
    /// - 後: 番地と port は次のソケットが持てる @test(sake-net-core winsock::stream::tests::a_closed_listener_resets_what_waits)
    pub fn close(&mut self, owner: O) {
        let Some(number) = self.numbers.remove(&owner) else { return };
        self.event_closed(number);
        if let Some(queue) = self.queues.remove(&number) {
            for end in queue.into_waiting() {
                self.streams.abort(end);
                self.sides.remove(&end);
                self.ports.release(end);
            }
        }
        self.streams.close(number);
        self.sides.remove(&number);
        self.refusals.remove(&number);
        self.reasons.remove(&number);
        self.mailboxes.remove(&number);
        self.outside.dials.remove(&number);
        self.outside.distrust.remove(&number);
        self.ports.release(number);
    }

    /// `gone` が真の持ち主のソケットを全て閉じる (プロセスの終わりと最後の WSACleanup)。
    ///
    /// # 契約
    /// - 後: `gone` でない持ち主は何も変わらない @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    pub fn close_where(&mut self, gone: impl Fn(O) -> bool) {
        let mut closed = Vec::new();
        for &owner in self.numbers.keys() {
            if gone(owner) {
                closed.push(owner);
            }
        }
        for owner in closed {
            self.close(owner);
        }
    }
}
