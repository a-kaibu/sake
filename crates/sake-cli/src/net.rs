//! ゲストの機械の外への TCP の接続と UDP の伝文を、このプロセスのソケットで運ぶ。
//!
//! つなぐのは別のスレッドで、つながった後は待たないソケットを区切りごとに回す。

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use sake_files::{Endpoint, Failure, Outbound, Stalled, Unreached};
use sake_linux::input::Input;

mod link;
mod names;
mod peer;
mod resolver;
mod talk;
mod tls;
mod windows;

pub(crate) use names::operating_system_names;
pub(crate) use resolver::{Alias, resolver};
pub(crate) use talk::source_address;
pub(crate) use windows::Outside;

use link::Link;
use peer::{Peer, Turn, later};

/// 返事を待つ長さ (Linux の `tcp_syn_retries` の 6 回分)。
const CONNECTING: Duration = Duration::from_secs(127);
/// ゲストが終わった後、何も運べないまま待つ長さ (Linux の持ち主の無い接続の `tcp_fin_timeout`)。
const LINGERING: Duration = Duration::from_secs(60);
/// 何も運べないときに、次に見るまで眠る長さ。
const NAP: Duration = Duration::from_millis(1);
/// 一度に運ぶ長さ。
const PIECE: usize = 65_536;

/// このプロセスの OS でつなぐ。
pub(crate) fn operating_system(to: SocketAddr) -> io::Result<TcpStream> {
    TcpStream::connect_timeout(&to, CONNECTING)
}

/// 返事を待っている接続。
struct Calling<D, T> {
    dialer: D,
    answer: Receiver<T>,
}

impl<D, T: Send + 'static> Calling<D, T> {
    /// `dialer` のために、別のスレッドで `work` を始める。
    fn start(dialer: D, work: impl FnOnce() -> T + Send + 'static) -> Calling<D, T> {
        let (sender, answer) = channel();
        // (受け取る側が無くなっていれば、結果は捨てる)
        std::thread::spawn(move || drop(sender.send(work())));
        Calling { dialer, answer }
    }
}

/// 返事の来た接続を、相手を待たないようにして、こちらの送り元の番地を添える。
fn settled(link: Link) -> io::Result<(Link, Endpoint)> {
    link.socket().set_nonblocking(true)?;
    let local = match link.socket().local_addr()? {
        SocketAddr::V4(local) => Endpoint { address: local.ip().octets(), port: local.port() },
        // (IPv6 の代わりの番地の先。ゲストには番地が無い)
        SocketAddr::V6(local) => Endpoint { address: [0; 4], port: local.port() },
    };
    Ok((link, local))
}

/// 返事の来たものを `waiting` から取り出す。
/// 返事をするスレッドが消えた接続には `lost` を返す。
fn arrived<D, T>(waiting: &mut Vec<Calling<D, T>>, lost: impl Fn() -> T) -> Vec<(D, T)> {
    let mut arrived = Vec::new();
    let mut left = Vec::with_capacity(waiting.len());
    for Calling { dialer, answer } in waiting.drain(..) {
        match answer.try_recv() {
            Ok(answered) => arrived.push((dialer, answered)),
            Err(TryRecvError::Empty) => left.push(Calling { dialer, answer }),
            Err(TryRecvError::Disconnected) => arrived.push((dialer, lost())),
        }
    }
    *waiting = left;
    arrived
}

/// 届かなかったわけ。
fn unreached(error: &io::Error) -> Unreached {
    let kind = error.kind();
    if kind == io::ErrorKind::ConnectionRefused {
        Unreached::Refused
    } else if kind == io::ErrorKind::TimedOut || kind == io::ErrorKind::WouldBlock {
        Unreached::TimedOut
    } else if kind == io::ErrorKind::HostUnreachable {
        Unreached::Host
    } else {
        Unreached::Network
    }
}

/// ゲストの進み具合 (どの OS の層でも同じ三つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guest {
    /// 続けられる。
    Ran,
    /// 何か届くまで進めない。
    Waiting,
    /// 終わった。記述子は閉じてある。
    Over,
}

/// 内部の食い違いを、実行を止める失敗にする。
const fn broken(stalled: Stalled) -> Failure {
    match stalled {
        Stalled::Broken(what) => Failure::Broken(what),
        Stalled::Later | Stalled::Gone => Failure::Broken("外の接続の口"),
    }
}

/// 外との接続の全て。
pub(crate) struct Network<C, D, K, S> {
    /// 番地へつなぐ手段。
    connect: C,
    /// ゲストに見せる代わりの番地の先。
    alias: Alias,
    calling: Vec<Calling<D, io::Result<TcpStream>>>,
    /// TLS の握手をしている接続。
    securing: Vec<Calling<D, Result<Link, tls::Failed>>>,
    peers: Vec<Peer<K>>,
    talkers: talk::Talkers<S>,
    piece: Vec<u8>,
}

impl<C: Fn(SocketAddr) -> io::Result<TcpStream> + Clone + Send + 'static, D, K, S: Copy + Ord> Network<C, D, K, S> {
    pub(crate) fn new(connect: C, alias: Alias) -> Network<C, D, K, S> {
        Network { connect, alias, calling: Vec::new(), securing: Vec::new(), peers: Vec::new(), talkers: talk::Talkers::new(), piece: vec![0; PIECE] }
    }

    /// 頼まれた接続を始め、返事の来たものをゲストに知らせる。何か知らせれば真。
    fn answer<O: Outbound<Dialer = D, Socket = K, Sender = S>>(&mut self, wire: &mut O) -> Result<bool, Stalled> {
        for (dialer, endpoint) in wire.dials() {
            let connect = self.connect.clone();
            let to = self.alias.outward(endpoint);
            self.calling.push(Calling::start(dialer, move || connect(to)));
        }
        let mut moved = false;
        for (dialer, answered) in arrived(&mut self.calling, || Err(io::ErrorKind::Other.into())) {
            moved = true;
            match answered.and_then(|stream| settled(Link::Plain(stream))) {
                Ok((link, local)) => {
                    if let Some(socket) = wire.dialled(dialer, local)? {
                        self.peers.push(Peer::new(socket, link));
                    }
                }
                Err(error) => wire.unreached(dialer, unreached(&error)),
            }
        }
        Ok(moved)
    }

    /// 返事と内容を一回運ぶ。何か運べば真。
    fn pump<O: Outbound<Dialer = D, Socket = K, Sender = S>>(&mut self, wire: &mut O) -> Result<bool, Stalled> {
        let mut moved = self.answer(wire)?;
        moved |= self.talkers.carry(self.alias, wire, &mut self.piece)?;
        let mut kept = Vec::with_capacity(self.peers.len());
        for mut peer in self.peers.drain(..) {
            let turn = peer.carry(wire, &mut self.piece)?;
            moved |= turn != Turn::Still;
            match turn {
                Turn::Still | Turn::Moved => kept.push(peer),
                Turn::Closed => wire.close(peer.socket),
                Turn::NetworkReset => wire.reset(peer.socket),
                Turn::GuestGone => {
                    // (読み残しのある接続は、終わりでなく切断にする)
                    socket2::SockRef::from(peer.socket_of()).set_linger(Some(Duration::ZERO)).map_err(|_| Stalled::Broken("外の接続を切れない"))?;
                    wire.close(peer.socket);
                }
            }
        }
        self.peers = kept;
        Ok(moved)
    }

    /// 区切りの後で運ぶ。[`Guest::Waiting`] なら、運ぶものか入力ができるか少し経つまで待つ。
    /// ゲストが終われば、送り終えていない内容を運び切る。
    ///
    /// # 契約
    /// - 拒む: 内部の表の食い違いなら `Failure`
    /// - 後: ゲストの送った内容は外へ、外の内容はゲストへ @test(sake-cli::bin/sake net::tests::a_guest_talks_to_a_server_outside)
    pub(crate) fn turn<O: Outbound<Dialer = D, Socket = K, Sender = S>>(&mut self, input: &mut impl Input, wire: &mut O, guest: Guest) -> Result<(), Failure> {
        let moved = self.pump(wire).map_err(broken)?;
        match guest {
            Guest::Ran => {}
            Guest::Waiting if moved => {}
            Guest::Waiting if wire.networking() => std::thread::sleep(NAP),
            // (読み込みの失敗は、次に入力を読むところが終わり方にする)
            Guest::Waiting => drop(input.wait(None)),
            Guest::Over => self.drain(wire).map_err(broken)?,
        }
        Ok(())
    }

    fn drain<O: Outbound<Dialer = D, Socket = K, Sender = S>>(&mut self, wire: &mut O) -> Result<(), Stalled> {
        let mut since = Instant::now();
        while self.peers.iter().any(|peer| !peer.shut) && since.elapsed() < LINGERING {
            if self.pump(wire)? {
                since = Instant::now();
            } else {
                std::thread::sleep(NAP);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
