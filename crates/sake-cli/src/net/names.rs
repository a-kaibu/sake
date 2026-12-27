//! ゲストの問うよその機械の名前を、このプロセスの名前解決で引く。引くのは別のスレッド。

use std::io;
use std::net::{SocketAddr, ToSocketAddrs as _};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use sake_net_core::winsock::outside::Resolver;

/// 名前を引く手段。
pub(crate) type Resolve = fn(&str) -> io::Result<Vec<SocketAddr>>;

/// このプロセスの OS で引く。
pub(crate) fn operating_system_names(name: &str) -> io::Result<Vec<SocketAddr>> {
    Ok((name, 0).to_socket_addrs()?.collect())
}

/// 引いている問いの全て。
pub(crate) struct Lookups {
    resolve: Resolve,
    asking: Vec<(u64, Receiver<Vec<[u8; 4]>>)>,
}

impl Lookups {
    pub(crate) const fn new(resolve: Resolve) -> Lookups {
        Lookups { resolve, asking: Vec::new() }
    }

    /// 頼まれた名前を引き始め、引けたものをゲストに知らせる。何か知らせれば真。
    pub(crate) fn pump(&mut self, wire: &mut impl Resolver) -> bool {
        for (lookup, name) in wire.lookups() {
            let (sender, answer) = channel();
            let resolve = self.resolve;
            // (受け取る側が無くなっていれば、答えは捨てる)
            std::thread::spawn(move || drop(sender.send(addresses(resolve, &name))));
            self.asking.push((lookup, answer));
        }
        let asked = self.asking.len();
        self.asking.retain(|(lookup, answer)| match answer.try_recv() {
            Ok(found) => {
                wire.resolved(*lookup, found);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                wire.resolved(*lookup, Vec::new());
                false
            }
        });
        self.asking.len() != asked
    }
}

/// `name` の IPv4 の番地。引けない名前には無い。
fn addresses(resolve: Resolve, name: &[u8]) -> Vec<[u8; 4]> {
    let Ok(name) = std::str::from_utf8(name) else { return Vec::new() };
    match resolve(name) {
        Ok(found) => found.into_iter().filter_map(v4).collect(),
        Err(_) => Vec::new(),
    }
}

const fn v4(address: SocketAddr) -> Option<[u8; 4]> {
    match address {
        SocketAddr::V4(address) => Some(address.ip().octets()),
        SocketAddr::V6(_) => None,
    }
}
