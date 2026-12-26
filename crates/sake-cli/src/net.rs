//! ゲストの機械の外への TCP の接続を、このプロセスのソケットで運ぶ。
//!
//! つなぐのは別のスレッドで、つながった後は待たないソケットを区切りごとに回す。

use std::collections::VecDeque;
use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use sake_files::store::InMemory;
use sake_files::{Dialer, Endpoint, Failure, Refusal, RemoteSocket, Unreached, Wire};
use sake_linux::input::Input;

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
struct Calling {
    dialer: Dialer,
    answer: Receiver<io::Result<TcpStream>>,
}

/// つながった接続。
struct Peer {
    socket: RemoteSocket,
    stream: TcpStream,
    /// ゲストから受けて、まだ外へ書いていない内容。
    upward: VecDeque<u8>,
    /// 外から受けて、まだゲストへ送っていない内容。
    downward: VecDeque<u8>,
    /// ゲストが送りを終えた。
    guest_done: bool,
    /// それを外へ伝えた。
    shut: bool,
    /// 外の相手が送りを終えた。
    network_done: bool,
    /// それをゲストへ伝えた。
    finished: bool,
}

/// 一回運んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// 何も運べなかった。
    Still,
    /// 何か運んだ。
    Moved,
    /// 両方の向きが終わった。
    Closed,
    /// 外の相手が切断した。
    NetworkReset,
    /// ゲストが読み残して閉じたか、閉じた後に内容が届いた。
    GuestGone,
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

/// 後でもう一度できる失敗か。
fn later(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

impl Peer {
    /// ゲストから外へ運ぶ。
    fn upload(&mut self, wire: &mut Wire<'_, InMemory>, piece: &mut [u8]) -> Result<Turn, Failure> {
        let mut turn = Turn::Still;
        if self.upward.is_empty() && !self.guest_done {
            match wire.remote_receive(&self.socket, piece) {
                Ok(count) => {
                    self.guest_done = count == 0;
                    self.upward.extend(piece.iter().take(count));
                    turn = Turn::Moved;
                }
                Err(Failure::Refused(Refusal::WouldBlock)) => {}
                Err(Failure::Refused(Refusal::ConnectionReset)) => return Ok(Turn::GuestGone),
                Err(failure) => return Err(failure),
            }
        }
        if !self.upward.is_empty() {
            match self.stream.write(self.upward.make_contiguous()) {
                Ok(count) => {
                    self.upward.drain(..count);
                    turn = Turn::Moved;
                }
                Err(error) if later(&error) => {}
                Err(_) => return Ok(Turn::NetworkReset),
            }
        }
        if self.upward.is_empty() && self.guest_done && !self.shut {
            // (相手が先に切っていれば、伝える先が無い)
            if self.stream.shutdown(Shutdown::Write).is_err() {
                return Ok(Turn::NetworkReset);
            }
            self.shut = true;
            turn = Turn::Moved;
        }
        Ok(turn)
    }

    /// 外からゲストへ運ぶ。
    fn download(&mut self, wire: &mut Wire<'_, InMemory>, piece: &mut [u8]) -> Result<Turn, Failure> {
        let mut turn = Turn::Still;
        if self.downward.is_empty() && !self.network_done {
            match self.stream.read(piece) {
                Ok(count) => {
                    self.network_done = count == 0;
                    self.downward.extend(piece.iter().take(count));
                    turn = Turn::Moved;
                }
                Err(error) if later(&error) => {}
                Err(_) => return Ok(Turn::NetworkReset),
            }
        }
        if !self.downward.is_empty() {
            match wire.remote_send(&self.socket, self.downward.make_contiguous()) {
                Ok(count) => {
                    self.downward.drain(..count);
                    turn = Turn::Moved;
                }
                Err(Failure::Refused(Refusal::WouldBlock)) => {}
                Err(Failure::Refused(Refusal::NoReader | Refusal::ConnectionReset)) => return Ok(Turn::GuestGone),
                Err(failure) => return Err(failure),
            }
        } else if self.network_done && !self.finished {
            wire.remote_finish(&self.socket)?;
            self.finished = true;
            turn = Turn::Moved;
        }
        Ok(turn)
    }

    fn carry(&mut self, wire: &mut Wire<'_, InMemory>, piece: &mut [u8]) -> Result<Turn, Failure> {
        let up = self.upload(wire, piece)?;
        if matches!(up, Turn::NetworkReset | Turn::GuestGone) {
            return Ok(up);
        }
        let down = self.download(wire, piece)?;
        if matches!(down, Turn::NetworkReset | Turn::GuestGone) {
            return Ok(down);
        }
        if self.shut && self.finished {
            return Ok(Turn::Closed);
        }
        Ok(if down == Turn::Still { up } else { down })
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

/// 外との接続の全て。
pub(crate) struct Network<C> {
    /// 番地へつなぐ手段。
    connect: C,
    calling: Vec<Calling>,
    peers: Vec<Peer>,
    piece: Vec<u8>,
}

impl<C: Fn(SocketAddr) -> io::Result<TcpStream> + Clone + Send + 'static> Network<C> {
    pub(crate) fn new(connect: C) -> Network<C> {
        Network { connect, calling: Vec::new(), peers: Vec::new(), piece: vec![0; PIECE] }
    }

    /// 頼まれた接続を始め、返事の来たものをゲストに知らせる。何か知らせれば真。
    fn answer(&mut self, wire: &mut Wire<'_, InMemory>) -> Result<bool, Failure> {
        for dial in wire.dials() {
            let (sender, answer) = channel();
            let connect = self.connect.clone();
            let Endpoint { address, port } = dial.to;
            let to = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::from(address), port));
            // (受け取る側が無くなっていれば、接続は捨てる)
            std::thread::spawn(move || drop(sender.send(connect(to))));
            self.calling.push(Calling { dialer: dial.dialer, answer });
        }
        let mut moved = false;
        let mut waiting = Vec::with_capacity(self.calling.len());
        for Calling { dialer, answer } in self.calling.drain(..) {
            let answered = match answer.try_recv() {
                Ok(answered) => answered,
                Err(TryRecvError::Empty) => {
                    waiting.push(Calling { dialer, answer });
                    continue;
                }
                Err(TryRecvError::Disconnected) => Err(io::ErrorKind::Other.into()),
            };
            moved = true;
            let ready = answered.and_then(|stream| {
                stream.set_nonblocking(true)?;
                match stream.local_addr()? {
                    SocketAddr::V4(local) => Ok((stream, Endpoint { address: local.ip().octets(), port: local.port() })),
                    SocketAddr::V6(_) => Err(io::ErrorKind::Unsupported.into()),
                }
            });
            match ready {
                Ok((stream, local)) => {
                    if let Some(socket) = wire.dialled(dialer, local)? {
                        self.peers.push(Peer { socket, stream, upward: VecDeque::new(), downward: VecDeque::new(), guest_done: false, shut: false, network_done: false, finished: false });
                    }
                }
                Err(error) => wire.unreached(dialer, unreached(&error)),
            }
        }
        self.calling = waiting;
        Ok(moved)
    }

    /// 返事と内容を一回運ぶ。何か運べば真。
    fn pump(&mut self, wire: &mut Wire<'_, InMemory>) -> Result<bool, Failure> {
        let mut moved = self.answer(wire)?;
        let mut kept = Vec::with_capacity(self.peers.len());
        for mut peer in self.peers.drain(..) {
            let turn = peer.carry(wire, &mut self.piece)?;
            moved |= turn != Turn::Still;
            match turn {
                Turn::Still | Turn::Moved => kept.push(peer),
                Turn::Closed => wire.remote_close(peer.socket),
                Turn::NetworkReset => wire.remote_reset(peer.socket),
                Turn::GuestGone => {
                    // (読み残しのある接続は、終わりでなく切断にする)
                    socket2::SockRef::from(&peer.stream).set_linger(Some(Duration::ZERO)).map_err(|_| Failure::Broken("外の接続を切れない"))?;
                    wire.remote_close(peer.socket);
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
    pub(crate) fn turn(&mut self, input: &mut impl Input, mut wire: Wire<'_, InMemory>, guest: Guest) -> Result<(), Failure> {
        let moved = self.pump(&mut wire)?;
        match guest {
            Guest::Ran => {}
            Guest::Waiting if moved => {}
            Guest::Waiting if wire.networking() => std::thread::sleep(NAP),
            // (読み込みの失敗は、次に入力を読むところが終わり方にする)
            Guest::Waiting => drop(input.wait(None)),
            Guest::Over => self.drain(&mut wire)?,
        }
        Ok(())
    }

    fn drain(&mut self, wire: &mut Wire<'_, InMemory>) -> Result<(), Failure> {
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
