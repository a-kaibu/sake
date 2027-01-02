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

mod choose;
pub mod ioctl;
pub mod transfer;
pub use choose::{Refusal, Kind, Family, Choice, Asked, choose, Inheritance, flagged, OVERLAPPED, SocketOption, Named, option_of, Got, got};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod flag_tests;
#[cfg(test)]
mod ioctl_tests;
#[cfg(test)]
mod tests;

/// AF_UNSPEC。
const AF_UNSPEC: u32 = 0;
/// AF_INET。
const AF_INET: u32 = 2;
/// AF_INET6。
const AF_INET6: u32 = 23;
/// 種類を手順で決める指定。
const SOCK_ANY: u32 = 0;
/// SOCK_STREAM。
const SOCK_STREAM: u32 = 1;
/// SOCK_DGRAM。
const SOCK_DGRAM: u32 = 2;
/// SOCK_RAW。
const SOCK_RAW: u32 = 3;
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

/// 一つのソケットの覚え。`H` はハンドルの番号。
#[derive(Clone, Copy, Debug, Save)]
pub struct Socket<H> {
    /// 作ったときのハンドルの番号。
    handle: H,
    /// 種類。
    pub kind: Kind,
    /// 待たない (FIONBIO)。
    pub nonblocking: bool,
    /// 番地の家族。
    pub family: Family,
    /// 作ったときの継ぎ方 (受け付けたソケットが引き継ぐ。ハンドルの旗を後で変えても変わらない)。
    pub inheritance: Inheritance,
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
    entries: BTreeMap<K, Socket<H>>,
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
    pub fn add(&mut self, key: K, handle: H, (kind, family, inheritance): (Kind, Family, Inheritance)) {
        let stale = self.entries.iter().find(|(_, socket)| socket.handle == handle).map(|(old, _)| *old);
        if let Some(old) = stale {
            self.entries.remove(&old);
        }
        self.entries.insert(key, Socket { handle, kind, nonblocking: false, family, inheritance });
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
