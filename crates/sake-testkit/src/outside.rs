//! `guest/winfetch.c` の相手。TCP で一行を受けて返し、UDP の一つに答える。

use std::io::{self, Read as _, Write as _};
use std::net::{TcpListener, UdpSocket};
use std::thread::JoinHandle;

/// 相手とやり取りできた `winfetch` の出力 (改行は LF)。
pub const WINFETCH_SAID: &str = "getaddrinfo=0\nconnect=0\nsend=5\nshutdown=0\nstream pong\nsendto=8\nrecvfrom=6\ndatagram answer\n";

/// ゲストから受けるもの (TCP の中身と UDP の伝文)。
pub const WINFETCH_ASKED: (&[u8], &[u8]) = (b"ping\n", b"question");

/// `stream` の接続一つと `datagram` の伝文一つに答え、受けたものを返すスレッド。
#[must_use]
pub fn answer_winfetch(stream: TcpListener, datagram: UdpSocket) -> JoinHandle<io::Result<(Vec<u8>, Vec<u8>)>> {
    std::thread::spawn(move || {
        let (mut peer, _) = stream.accept()?;
        let mut asked = Vec::new();
        peer.read_to_end(&mut asked)?;
        peer.write_all(b"pong")?;
        drop(peer);
        let mut letter = vec![0; 64];
        let (length, from) = datagram.recv_from(&mut letter)?;
        datagram.send_to(b"answer", from)?;
        letter.truncate(length);
        Ok((asked, letter))
    })
}
