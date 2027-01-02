//! 要求を送る相手: 本物の Xvfb と sake のサーバー。

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use sake_geom::{Point, Size};
use sake_x11::keyboard::{Motion, Stroke};
use sake_x11::{Client, Server};

use super::*;

pub(super) const SCREEN: Size<u16> = Size { width: 1024, height: 768 };

/// 要求の列を送る相手。
pub(super) trait Target {
    fn send(&mut self, bytes: &[u8]);
    /// `length` バイトを受ける。
    fn receive(&mut self, length: usize) -> Vec<u8>;
    /// ポインタを `at` に動かして左のボタンを押して離す。
    fn click(&mut self, at: Point<i16>);
    /// `stroke` のキーを打つ。
    fn type_stroke(&mut self, stroke: Stroke);
}

pub(super) struct Xvfb {
    pub(super) server: Child,
    pub(super) stream: UnixStream,
    /// 入力を送る別の接続と、XTEST の要求の番号。
    pub(super) hand: UnixStream,
    pub(super) xtest: u8,
}

impl Drop for Xvfb {
    fn drop(&mut self) {
        self.server.kill().unwrap();
        self.server.wait().unwrap();
    }
}

pub(super) fn read(stream: &mut UnixStream, length: usize) -> Vec<u8> {
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).expect("X サーバーの返事が足りない");
    bytes
}

/// キーの割り当てが変わった知らせ。Xvfb は XTEST のキーボードを初めて使う時に全ての接続へ送る。入力の装置の無い sake には
/// 起こらないので、比べない。
pub(super) const MAPPING_NOTIFY: u8 = 34;

/// 返事・誤り・出来事の一つ。
pub(super) fn packet(mut read: impl FnMut(usize) -> Vec<u8>, order: Order) -> Vec<u8> {
    let mut packet = read(32);
    // 返事と拡張の出来事 (GenericEvent) は 32 バイトより長いことがある。
    if packet[0] == 1 || packet[0] & 0x7F == 35 {
        let words = order.u32(&packet[4..8]);
        packet.extend(read(usize::try_from(words).unwrap().saturating_mul(4)));
    }
    packet
}

impl Xvfb {
    pub(super) fn start(order: Order) -> (Xvfb, Vec<u8>) {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "1024x768x24", "-nolisten", "tcp", "-ac", "-noreset"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb を始められない (xvfb を入れる)");
        let mut display = String::new();
        BufReader::new(server.stdout.take().unwrap()).read_line(&mut display).unwrap();
        let path = format!("/tmp/.X11-unix/X{}", display.trim());
        let open = |order: Order| {
            let mut stream = UnixStream::connect(&path).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            stream.write_all(&greeting(order)).unwrap();
            let mut setup = read(&mut stream, 8);
            assert_eq!(setup[0], 1, "Xvfb が接続を断った");
            let words = order.u16(&setup[6..8]);
            setup.extend(read(&mut stream, usize::from(words).saturating_mul(4)));
            (stream, setup)
        };
        let (stream, setup) = open(order);
        let (mut hand, _) = open(Order::Little);
        hand.write_all(&Request::new(Order::Little, 98, 0).u16(5).u16(0).padded(b"XTEST").finish()).unwrap();
        let xtest = read(&mut hand, 32);
        assert_eq!(xtest[8], 1, "Xvfb に XTEST が無い");
        (Xvfb { server, stream, hand, xtest: xtest[9] }, setup)
    }
}

impl Target for Xvfb {
    fn send(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).unwrap();
    }

    fn receive(&mut self, length: usize) -> Vec<u8> {
        read(&mut self.stream, length)
    }

    fn click(&mut self, at: Point<i16>) {
        self.fake(&[(6, 0), (4, 1), (5, 1)], at);
    }

    fn type_stroke(&mut self, stroke: Stroke) {
        let inputs: Vec<_> = stroke.presses().into_iter().map(|press| (match press.motion { Motion::Down => 2, Motion::Up => 3 }, press.code)).collect();
        self.fake(&inputs, Point { x: 0, y: 0 });
    }
}

impl Xvfb {
    /// XTEST で入力を作る。組は出来事の番号と、ボタンかキーの番号。`at` はポインタの移動の行き先。
    pub(super) fn fake(&mut self, inputs: &[(u8, u8)], at: Point<i16>) {
        for &(kind, detail) in inputs {
            let mut fake = vec![self.xtest, 2, 9, 0, kind, detail, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            fake.extend([0; 8]);
            fake.extend(at.x.to_le_bytes());
            fake.extend(at.y.to_le_bytes());
            fake.extend([0; 8]);
            self.hand.write_all(&fake).unwrap();
        }
        // 出来事が配り終わるまで、入力の接続で一往復する。
        self.hand.write_all(&Request::new(Order::Little, 43, 0).finish()).unwrap();
        let mut answer = read(&mut self.hand, 32);
        while answer[0] == MAPPING_NOTIFY {
            answer = read(&mut self.hand, 32);
        }
        assert_eq!(answer[0], 1, "XTEST の入力が断られた");
    }
}

pub(super) struct Sake {
    pub(super) server: Server,
    pub(super) client: Client,
    pub(super) received: Vec<u8>,
    pub(super) time: u32,
}

impl Sake {
    pub(super) fn start(order: Order) -> (Sake, Vec<u8>) {
        let mut server = Server::new(SCREEN);
        let client = server.connect().unwrap();
        server.receive(client, &greeting(order)).unwrap().unwrap();
        let setup = server.take(client);
        (Sake { server, client, received: Vec::new(), time: 1 }, setup)
    }
}

impl Target for Sake {
    fn send(&mut self, bytes: &[u8]) {
        self.server.receive(self.client, bytes).unwrap().unwrap();
        self.received.extend(self.server.take(self.client));
    }

    fn receive(&mut self, length: usize) -> Vec<u8> {
        assert!(self.received.len() >= length, "sake の返事が足りない");
        self.received.drain(..length).collect()
    }

    fn click(&mut self, at: Point<i16>) {
        self.time = self.time.wrapping_add(1);
        self.server.click(Point { x: i32::from(at.x), y: i32::from(at.y) }, self.time).unwrap();
        self.received.extend(self.server.take(self.client));
    }

    fn type_stroke(&mut self, stroke: Stroke) {
        self.time = self.time.wrapping_add(1);
        self.server.type_stroke(stroke, self.time);
        self.received.extend(self.server.take(self.client));
    }
}
