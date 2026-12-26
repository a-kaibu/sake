//! Windows の機械の中の通信: どのソケットがどの番地と port を持ち、待ち受けているか。
//!
//! 表は機械に一つで、全てのプロセスのソケットが同じ port を取り合う。`O` はソケットの持ち主 (プロセスと通し番号) の名前。
//! Windows 実機 (guest/winbind.golden) で測った規則:
//! - 番地と port が同じ二つは、運び方が同じなら持てない。0.0.0.0 と決まった番地は別々に持てる。
//! - 番地を持ったソケットの二度目の bind と、番地を持たないソケットの listen は断る。listen は何度呼んでも成功する。
//! - UDP のソケットは待ち受けられない。
//! - 持てる番地は 127.0.0.0/8 と 0.0.0.0 だけ。
//! - 閉じたソケットの番地と port は、すぐ次のソケットが持てる。CloseHandle で閉じても同じ。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::inet::{Claim, Endpoint, Ports, Right, Stack, Taken, Transport};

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
///
/// 篩型で絞らない: どのバイト列でも
#[must_use]
pub const fn read(name: [u8; NAME]) -> (u16, Endpoint) {
    let [family_low, family_high, port_high, port_low, first, second, third, fourth, ..] = name;
    (u16::from_le_bytes([family_low, family_high]), Endpoint { address: [first, second, third, fourth], port: u16::from_be_bytes([port_high, port_low]) })
}

/// AF_INET の番地と port `name` の sockaddr_in。後ろの 8 バイトは 0。
///
/// # 契約
/// - 後: 家族は 2、port は大きい桁が先 @test(sake-net-core winsock::tests::a_name_comes_back)
///
/// 篩型で絞らない: どの番地でも
#[must_use]
pub const fn written(name: Endpoint) -> [u8; NAME] {
    let [port_high, port_low] = name.port.to_be_bytes();
    let [first, second, third, fourth] = name.address;
    [2, 0, port_high, port_low, first, second, third, fourth, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// 機械に一つの通信の表。
#[derive(Debug, Save)]
pub struct Machine<O: Ord> {
    #[save(1)]
    ports: Ports,
    /// 表に載せたソケットの番号。
    #[save(2)]
    numbers: BTreeMap<O, u64>,
    /// 次の番号。
    #[save(3)]
    next: u64,
}

impl<O: Ord> Default for Machine<O> {
    fn default() -> Self {
        Machine { ports: Ports::of(Stack::Windows), numbers: BTreeMap::new(), next: 0 }
    }
}

impl<O: Copy + Ord> Machine<O> {
    /// ソケット `owner` に番地と port を持たせる (`bind`)。
    ///
    /// # 契約
    /// - 拒む: この機械の番地でなければ `AddressNotAvailable`、持っていれば `Invalid`、他が持つ番地と port なら `AddressInUse`
    /// - 後: port が 0 なら 49152 からの空いた port @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    /// - 変える: self
    /// - 失敗: 変えうる self — 使った番号が進む
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn bind(&mut self, owner: O, transport: Transport, wanted: Endpoint) -> Result<(), Denied> {
        if self.numbers.contains_key(&owner) {
            return Err(Denied::Invalid);
        }
        let number = self.next;
        self.next = self.next.saturating_add(1);
        let claim = Claim { transport, wanted, reuse: false };
        self.ports.bind(number, claim, Right::Privileged).map_err(refused)?;
        self.numbers.insert(owner, number);
        Ok(())
    }

    /// ソケット `owner` が待ち受けを始める (`listen`)。
    ///
    /// # 契約
    /// - 拒む: UDP なら `OperationNotSupported`、番地を持たなければ `Invalid`
    /// - 後: 待ち受ける @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    /// - 変える: self
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn listen(&mut self, owner: O, transport: Transport) -> Result<(), Denied> {
        if transport == Transport::Datagram {
            return Err(Denied::OperationNotSupported);
        }
        let number = *self.numbers.get(&owner).ok_or(Denied::Invalid)?;
        self.ports.listening(number).map_err(refused)
    }

    /// ソケット `owner` の持つ番地と port (`getsockname`)。持っていなければ `None`。
    #[must_use]
    pub fn name(&self, owner: O) -> Option<Endpoint> {
        self.numbers.get(&owner).map(|&number| self.ports.endpoint(number))
    }

    /// ソケット `owner` を閉じる。
    pub fn close(&mut self, owner: O) {
        if let Some(number) = self.numbers.remove(&owner) {
            self.ports.release(number);
        }
    }

    /// `gone` が真の持ち主のソケットを全て閉じる (プロセスの終わりと最後の WSACleanup)。
    ///
    /// # 契約
    /// - 後: `gone` でない持ち主は何も変わらない @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの持ち主でも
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
