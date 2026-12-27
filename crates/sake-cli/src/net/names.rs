//! ゲストの問うよその機械の名前を、このプロセスの OS の `getaddrinfo` で引く。引くのは別のスレッド。

use std::net::SocketAddr;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use dns_lookup::{AddrInfoHints, SockType, getaddrinfo};
use sake_net_core::winsock::outside::Resolver;
use sake_net_core::winsock::resolve::Found;

/// 名前を引く手段。引けない名前は何も無い [`Found`]。
pub(crate) type Resolve = fn(&str) -> Found;

/// `ai_flags` の AI_CANONNAME (Linux・macOS・Windows で同じ値)。
const CANONICAL: i32 = 2;

/// このプロセスの OS で、番地と正しい名前を引く。
pub(crate) fn operating_system_names(name: &str) -> Found {
    // (種類を一つに絞らないと、同じ番地が種類の数だけ並ぶ)
    let hints = AddrInfoHints { flags: CANONICAL, socktype: SockType::Stream.into(), ..AddrInfoHints::default() };
    let mut found = Found::default();
    let Ok(answers) = getaddrinfo(Some(name), None, Some(hints)) else { return found };
    for answer in answers.flatten() {
        match answer.sockaddr {
            SocketAddr::V4(address) => found.four.push(address.ip().octets()),
            SocketAddr::V6(_) => found.six = true,
        }
        found.canonical = found.canonical.or_else(|| answer.canonname.map(String::into_bytes));
    }
    found
}

/// 引いている問いの全て。
pub(crate) struct Lookups {
    resolve: Resolve,
    asking: Vec<(u64, Receiver<Found>)>,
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
            std::thread::spawn(move || drop(sender.send(found(resolve, &name))));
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
                wire.resolved(*lookup, Found::default());
                false
            }
        });
        self.asking.len() != asked
    }
}

/// `name` を引く。UTF-8 でない名前は引けない。
fn found(resolve: Resolve, name: &[u8]) -> Found {
    let Ok(name) = std::str::from_utf8(name) else { return Found::default() };
    resolve(name)
}
