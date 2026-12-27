//! 本物の X サーバー (X.Org の Xvfb) との比較。同じ要求の列を Xvfb と [`sake_x11::Server`] に送り、返事・誤り・出来事の
//! 並びが同じことを確かめる。違ってよいのはサーバーが選ぶ番号 (根のウィンドウ、接続の番号の土台) と時刻だけ。
//!
//! Xvfb が要る (Debian・Ubuntu の xvfb)。

#![cfg(target_os = "linux")]

#[cfg(test)]
mod compared {
    use std::collections::BTreeSet;
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    use sake_geom::{Point, Size};
    use sake_x11::keyboard::Stroke;
    use sake_x11::{Client, Server};

    const SCREEN: Size<u16> = Size { width: 1024, height: 768 };

    /// 要求の列を送る相手。
    trait Target {
        fn send(&mut self, bytes: &[u8]);
        /// `length` バイトを受ける。
        fn receive(&mut self, length: usize) -> Vec<u8>;
        /// ポインタを `at` に動かして左のボタンを押して離す。
        fn click(&mut self, at: Point<i16>);
        /// `stroke` のキーを打つ。
        fn type_stroke(&mut self, stroke: Stroke);
    }

    struct Xvfb {
        server: Child,
        stream: UnixStream,
        /// 入力を送る別の接続と、XTEST の要求の番号。
        hand: UnixStream,
        xtest: u8,
    }

    impl Drop for Xvfb {
        fn drop(&mut self) {
            self.server.kill().unwrap();
            self.server.wait().unwrap();
        }
    }

    fn read(stream: &mut UnixStream, length: usize) -> Vec<u8> {
        let mut bytes = vec![0; length];
        stream.read_exact(&mut bytes).expect("X サーバーの返事が足りない");
        bytes
    }

    /// キーの割り当てが変わった知らせ。Xvfb は XTEST のキーボードを初めて使う時に全ての接続へ送る。入力の装置の無い sake には
    /// 起こらないので、比べない。
    const MAPPING_NOTIFY: u8 = 34;

    /// 返事・誤り・出来事の一つ。
    fn packet(mut read: impl FnMut(usize) -> Vec<u8>, order: Order) -> Vec<u8> {
        let mut packet = read(32);
        if packet[0] == 1 {
            let words = order.u32(&packet[4..8]);
            packet.extend(read(usize::try_from(words).unwrap().saturating_mul(4)));
        }
        packet
    }

    impl Xvfb {
        fn start(order: Order) -> (Xvfb, Vec<u8>) {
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
            let code = stroke.code();
            let at = Point { x: 0, y: 0 };
            if stroke.shifted() {
                self.fake(&[(2, 50), (2, code), (3, code), (3, 50)], at);
            } else {
                self.fake(&[(2, code), (3, code)], at);
            }
        }
    }

    impl Xvfb {
        /// XTEST で入力を作る。組は出来事の番号と、ボタンかキーの番号。`at` はポインタの移動の行き先。
        fn fake(&mut self, inputs: &[(u8, u8)], at: Point<i16>) {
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

    struct Sake {
        server: Server,
        client: Client,
        received: Vec<u8>,
        time: u32,
    }

    impl Sake {
        fn start(order: Order) -> (Sake, Vec<u8>) {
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

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Order {
        Little,
        Big,
    }

    impl Order {
        fn u16(self, bytes: &[u8]) -> u16 {
            let bytes = [bytes[0], bytes[1]];
            match self {
                Order::Little => u16::from_le_bytes(bytes),
                Order::Big => u16::from_be_bytes(bytes),
            }
        }

        fn u32(self, bytes: &[u8]) -> u32 {
            let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
            match self {
                Order::Little => u32::from_le_bytes(bytes),
                Order::Big => u32::from_be_bytes(bytes),
            }
        }
    }

    fn greeting(order: Order) -> Vec<u8> {
        let mut bytes = match order {
            Order::Little => vec![b'l', 0, 11, 0, 0, 0],
            Order::Big => vec![b'B', 0, 0, 11, 0, 0],
        };
        bytes.resize(12, 0);
        bytes
    }

    /// 組み立て中の要求。
    struct Request {
        order: Order,
        bytes: Vec<u8>,
    }

    impl Request {
        fn new(order: Order, opcode: u8, data: u8) -> Request {
            Request { order, bytes: vec![opcode, data, 0, 0] }
        }

        fn u8(mut self, value: u8) -> Request {
            self.bytes.push(value);
            self
        }

        fn u16(mut self, value: u16) -> Request {
            self.bytes.extend(match self.order {
                Order::Little => value.to_le_bytes(),
                Order::Big => value.to_be_bytes(),
            });
            self
        }

        fn i16(self, value: i16) -> Request {
            self.u16(u16::from_ne_bytes(value.to_ne_bytes()))
        }

        fn u32(mut self, value: u32) -> Request {
            self.bytes.extend(match self.order {
                Order::Little => value.to_le_bytes(),
                Order::Big => value.to_be_bytes(),
            });
            self
        }

        fn padded(mut self, value: &[u8]) -> Request {
            self.bytes.extend_from_slice(value);
            while !self.bytes.len().is_multiple_of(4) {
                self.bytes.push(0);
            }
            self
        }

        fn finish(mut self) -> Vec<u8> {
            while !self.bytes.len().is_multiple_of(4) {
                self.bytes.push(0);
            }
            let units = u16::try_from(self.bytes.len() / 4).unwrap();
            let units = match self.order {
                Order::Little => units.to_le_bytes(),
                Order::Big => units.to_be_bytes(),
            };
            self.bytes[2..4].copy_from_slice(&units);
            self.bytes
        }
    }

    /// 一つの相手との会話。
    struct Talk<'a> {
        target: &'a mut dyn Target,
        order: Order,
        base: u32,
        mask: u32,
        root: u32,
        sent: u16,
        heard: Vec<Vec<u8>>,
        /// `InternAtom` の要求の番号。返事の名前の番号は、前から決まった 68 の後ではサーバーが選ぶ。
        interned: BTreeSet<u16>,
        /// `QueryFont` の要求の番号。返事の性質の名前の番号はサーバーが選ぶ。
        fonts: BTreeSet<u16>,
    }

    impl<'a> Talk<'a> {
        fn new(target: &'a mut dyn Target, order: Order, setup: &[u8]) -> Talk<'a> {
            let base = order.u32(&setup[12..16]);
            let mask = order.u32(&setup[16..20]);
            let vendor = usize::from(order.u16(&setup[24..26]));
            let formats = usize::from(setup[29]);
            let screen = vendor.next_multiple_of(4).saturating_add(formats.saturating_mul(8)).saturating_add(40);
            let root = order.u32(&setup[screen..]);
            Talk { target, order, base, mask, root, sent: 0, heard: Vec::new(), interned: BTreeSet::new(), fonts: BTreeSet::new() }
        }

        fn id(&self, number: u32) -> u32 {
            self.base.wrapping_add(number)
        }

        fn request(&self, opcode: u8, data: u8) -> Request {
            Request::new(self.order, opcode, data)
        }

        fn send(&mut self, request: Request) {
            self.sent = self.sent.wrapping_add(1);
            match request.bytes.first() {
                Some(16) => {
                    self.interned.insert(self.sent);
                }
                Some(47) => {
                    self.fonts.insert(self.sent);
                }
                _ => {}
            }
            self.target.send(&request.finish());
        }

        /// 返事の来る要求 (GetInputFocus) を送り、その返事までを受ける。
        fn sync(&mut self) {
            let request = self.request(43, 0);
            self.send(request);
            loop {
                let target = &mut *self.target;
                let packet = packet(|length| target.receive(length), self.order);
                let last = packet[0] == 1 && self.order.u16(&packet[2..4]) == self.sent;
                if packet[0] != MAPPING_NOTIFY {
                    self.heard.push(packet);
                }
                if last {
                    return;
                }
            }
        }

        fn click(&mut self, x: i16, y: i16) {
            self.target.click(Point { x, y });
            self.sync();
        }

        fn type_text(&mut self, text: &str) {
            for letter in text.bytes() {
                self.target.type_stroke(Stroke::typing(letter).unwrap());
            }
            self.sync();
        }

        /// サーバーの選ぶ番号を置き換え、使わない欄と時刻を 0 にした形。
        fn normalized(&self) -> Vec<Vec<u8>> {
            let rename = |packet: &mut Vec<u8>, at: usize| {
                let Some(field) = packet.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) else { return };
                let id = self.order.u32(&*field);
                let renamed = if id == self.root {
                    0xFFFF_0000
                } else if id & !self.mask == self.base {
                    0xEE00_0000 | (id & self.mask)
                } else {
                    return;
                };
                *field = renamed.to_be_bytes();
            };
            let mut atoms = Vec::new();
            self.heard
                .iter()
                .map(|packet| {
                    let mut packet = packet.clone();
                    // (欄の位置, 使う長さ)
                    let (ids, used): (&[usize], usize) = match packet[0] {
                        0 | 14 => (&[4], 11),
                        1 => (&[8, 12, 32, 36, 40], packet.len()),
                        2..=6 => (&[8, 12, 16], 31),
                    7 | 8 => (&[8, 12, 16], 32),
                        12 => (&[4], 18),
                        13 => (&[4], 21),
                        16 => (&[4, 8], 23),
                        15 => (&[4], 9),
                        22 => (&[4, 8, 12], 27),
                        24 => (&[4, 8], 16),
                        17 => (&[4, 8], 12),
                        18 | 19 => (&[4, 8], 13),
                        28 => (&[4], 17),
                        29 => (&[8], 16),
                        // `SendEvent` で送った出来事。番号があれば付け直し、中身は全部比べる。
                        0x80.. => (&[4, 8, 12], 32),
                        other => panic!("知らない出来事 {other}: {packet:?}"),
                    };
                    for &at in ids {
                        rename(&mut packet, at);
                    }
                    // 値の欄に意味の無い誤り (Request・Match・Access・Name・Length) は、Xorg が前の値を残す。
                    if packet[0] == 0 && [1, 8, 10, 15, 16].contains(&packet[1]) {
                        packet[4..8].fill(0);
                    }
                    // 出来事の 2 バイト目を使わないもの。
                    if [12, 13, 14, 15, 16, 17, 18, 19, 22, 24, 28, 29].contains(&packet[0]) {
                        packet[1] = 0;
                    }
                    if packet[0] == 1 && self.fonts.contains(&self.order.u16(&packet[2..4])) {
                        // 性質の名前は番号でなく中身を [`font_names`] で比べる。名前の値の番号も同じ。
                        let count = usize::from(self.order.u16(&packet[46..48]));
                        for property in packet[60..].chunks_mut(8).take(count) {
                            property[..4].fill(0);
                            if self.order.u32(&property[4..]) > 68 {
                                property[4..].fill(0);
                            }
                        }
                    }
                    if packet[0] == 1 && self.interned.contains(&self.order.u16(&packet[2..4])) {
                        let atom = self.order.u32(&packet[8..12]);
                        if atom > 68 {
                            if !atoms.contains(&atom) {
                                atoms.push(atom);
                            }
                            let nth = atoms.iter().position(|known| *known == atom).unwrap();
                            packet[8..12].copy_from_slice(&(0xAA00_0000 | u32::try_from(nth).unwrap()).to_be_bytes());
                        }
                    }
                    packet[used..].fill(0);
                    match packet[0] {
                        2..=8 | 29 => packet[4..8].fill(0),
                        28 => packet[12..16].fill(0),
                        _ => {}
                    }
                    packet
                })
                .collect()
        }
    }

    /// `script` を両方に送り、受けたものを比べる。
    fn compare(order: Order, script: impl Fn(&mut Talk<'_>)) {
        let (mut real, setup) = Xvfb::start(order);
        let mut wanted = Talk::new(&mut real, order, &setup);
        script(&mut wanted);
        wanted.sync();
        let wanted = wanted.normalized();
        let (mut sake, setup) = Sake::start(order);
        let mut seen = Talk::new(&mut sake, order, &setup);
        script(&mut seen);
        seen.sync();
        let seen = seen.normalized();
        for (index, (wanted, seen)) in wanted.iter().zip(&seen).enumerate() {
            assert_eq!(seen, wanted, "{order:?} の {index} 番目");
        }
        assert_eq!(seen.len(), wanted.len(), "{order:?}");
    }

    const EXPOSURE: u32 = 1 << 15;
    const STRUCTURE: u32 = 1 << 17;
    const SUBSTRUCTURE: u32 = 1 << 19;
    const VISIBILITY: u32 = 1 << 16;
    const PROPERTY: u32 = 1 << 22;
    const KEY: u32 = 1;
    const PRESS: u32 = 1 << 2;
    const RELEASE: u32 = 1 << 3;

    /// (番号, 親の番号 (0 は根), x, y, 幅, 高さ, 縁, 選ぶ出来事)
    type Made = (u32, u32, i16, i16, u16, u16, u16, u32);

    fn create(talk: &mut Talk<'_>, (number, parent, x, y, width, height, border, events): Made) {
        let parent = if parent == 0 { talk.root } else { talk.id(parent) };
        let request = talk.request(1, 0).u32(talk.id(number)).u32(parent).i16(x).i16(y).u16(width).u16(height).u16(border).u16(0).u32(0).u32(0x800).u32(events);
        talk.send(request);
    }

    fn on(talk: &mut Talk<'_>, opcode: u8, number: u32) {
        let request = talk.request(opcode, 0).u32(talk.id(number));
        talk.send(request);
    }

    fn atoms(talk: &mut Talk<'_>) {
        for atom in [0, 1, 4, 31, 39, 67, 68, 0x1234_5678] {
            let request = talk.request(17, 0).u32(atom);
            talk.send(request);
        }
        for atom in 1..=68 {
            let request = talk.request(17, 0).u32(atom);
            talk.send(request);
        }
        for (only, name) in [(0, "WM_NAME"), (1, "SAKE_MISSING"), (0, "SAKE_NEW"), (1, "SAKE_NEW"), (2, "X")] {
            let request = talk.request(16, only).u16(u16::try_from(name.len()).unwrap()).u16(0).padded(name.as_bytes());
            talk.send(request);
        }
    }

    fn errors(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
        create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
        create(talk, (2, 9, 0, 0, 10, 10, 0, 0));
        create(talk, (2, 0, 0, 0, 0, 10, 0, 0));
        create(talk, (2, 0, 0, 0, 10, 10, 0, 0xFF00_0000));
        for opcode in [4, 8, 10, 14, 15] {
            on(talk, opcode, 9);
        }
        let request = talk.request(8, 0).u32(1).u32(2);
        talk.send(request);
        let request = talk.request(120, 0);
        talk.send(request);
        let request = talk.request(55, 0).u32(talk.id(3)).u32(talk.id(1)).u32(1 << 30);
        talk.send(request);
        let request = talk.request(60, 0).u32(talk.id(3));
        talk.send(request);
        let request = talk.request(45, 0).u32(talk.id(4)).u16(9).u16(0).padded(b"no-such-f");
        talk.send(request);
        let request = talk.request(46, 0).u32(talk.id(4));
        talk.send(request);
        let request = talk.request(127, 0).u32(0).u32(0);
        talk.send(request);
    }

    fn windows(talk: &mut Talk<'_>) {
        let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(SUBSTRUCTURE);
        talk.send(request);
        create(talk, (1, 0, 10, 20, 200, 100, 2, EXPOSURE | STRUCTURE | SUBSTRUCTURE));
        create(talk, (2, 1, 5, 5, 40, 30, 1, EXPOSURE | STRUCTURE));
        create(talk, (3, 1, 30, 20, 50, 40, 0, EXPOSURE));
        create(talk, (4, 0, 150, 60, 100, 100, 0, EXPOSURE));
        on(talk, 8, 2);
        on(talk, 8, 3);
        on(talk, 8, 1);
        on(talk, 8, 1);
        on(talk, 8, 4);
        talk.sync();
        on(talk, 10, 3);
        on(talk, 10, 4);
        on(talk, 8, 3);
        on(talk, 8, 4);
        talk.sync();
        for number in [1, 2, 3] {
            on(talk, 14, number);
            on(talk, 15, number);
        }
        // ClearArea の Expose は、見えている所だけ。
        let request = talk.request(61, 1).u32(talk.id(1)).i16(0).i16(0).u16(0).u16(0);
        talk.send(request);
        on(talk, 4, 3);
        on(talk, 4, 1);
    }

    fn change(talk: &mut Talk<'_>, mode: u8, (kind, bits): (u32, u8), data: &[u32]) {
        let header = talk.request(18, mode).u32(talk.id(1)).u32(39).u32(kind).u8(bits).u8(0).u16(0).u32(u32::try_from(data.len()).unwrap());
        let request = data.iter().fold(header, |request, value| match bits {
            8 => request.u8(u8::try_from(*value).unwrap()),
            16 => request.u16(u16::try_from(*value).unwrap()),
            _ => request.u32(*value),
        });
        talk.send(request);
    }

    fn get(talk: &mut Talk<'_>, delete: u8, kind: u32, (offset, length): (u32, u32)) {
        let request = talk.request(20, delete).u32(talk.id(1)).u32(39).u32(kind).u32(offset).u32(length);
        talk.send(request);
    }

    fn properties(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 0, 0, 10, 10, 0, PROPERTY));
        get(talk, 0, 0, (0, 10));
        let letters: Vec<u32> = b"hello, world".iter().copied().map(u32::from).collect();
        change(talk, 0, (31, 8), &letters);
        change(talk, 2, (31, 8), &letters[..3]);
        change(talk, 1, (31, 8), &letters[..2]);
        change(talk, 2, (31, 16), &[1]);
        change(talk, 3, (31, 8), &[1]);
        change(talk, 0, (31, 9), &[1]);
        get(talk, 0, 0, (0, 100));
        get(talk, 0, 31, (1, 2));
        get(talk, 1, 6, (0, 100));
        get(talk, 0, 31, (100, 1));
        get(talk, 1, 31, (0, 100));
        get(talk, 0, 31, (0, 100));
        for bits in [16, 32] {
            change(talk, 0, (6, bits), &[1, 0x1234, 7]);
            get(talk, 0, 6, (0, 100));
        }
        for _ in 0..2 {
            let request = talk.request(19, 0).u32(talk.id(1)).u32(39);
            talk.send(request);
        }
    }

    fn clicks(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 100, 100, 200, 120, 3, PRESS));
        create(talk, (2, 1, 10, 10, 60, 20, 1, PRESS | RELEASE));
        create(talk, (3, 1, 100, 10, 60, 20, 0, 0));
        for number in [2, 3, 1] {
            on(talk, 8, number);
        }
        talk.sync();
        talk.click(120, 122);
        // 押下を選ばない子の上は、親が受ける。
        talk.click(220, 120);
        talk.click(105, 200);
        talk.click(900, 700);
    }

    /// 字形と GC の寸法を聞き、性質の名前と、名前の値を番号から引く。
    fn fonts(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
        let request = talk.request(45, 0).u32(talk.id(2)).u16(5).u16(0).padded(b"fixed");
        talk.send(request);
        let request = talk.request(55, 0).u32(talk.id(3)).u32(talk.id(1)).u32(0);
        talk.send(request);
        for number in [2, 3, 1] {
            on(talk, 47, number);
        }
        talk.sync();
        let reply = talk.heard.iter().find(|packet| packet.len() > 60).cloned().unwrap();
        let count = usize::from(talk.order.u16(&reply[46..48]));
        for property in reply[60..].chunks(8).take(count) {
            let (name, value) = (talk.order.u32(property), talk.order.u32(&property[4..]));
            for atom in [name, value] {
                // 1 から 68 は数の値でもありうる。名前を引くのは、決まった名前より後の番号と、性質の名前。
                if atom == name || atom > 120 {
                    let request = talk.request(17, 0).u32(atom);
                    talk.send(request);
                }
            }
        }
    }

    fn open(talk: &mut Talk<'_>, number: u32, name: &str) {
        let request = talk.request(45, 0).u32(talk.id(number)).u16(u16::try_from(name.len()).unwrap()).u16(0).padded(name.as_bytes());
        talk.send(request);
    }

    /// 名前の型で字形を開き、並べる。Xvfb の入れた字形によって答えが変わらない型だけを使う。
    fn names(talk: &mut Talk<'_>) {
        for (number, name) in [(1, "FIXED"), (2, "cur*"), (3, "f?xed"), (4, "-sake-no-such-*"), (5, "-misc-fixed-medium-r-semicondensed--13-120-75-75-c-60-iso8859-1")] {
            open(talk, number, name);
        }
        for (most, pattern) in [(10, "fixed"), (10, "6x13"), (10, "c?rsor"), (0, "fixed"), (10, "-sake-*")] {
            let request = talk.request(49, 0).u16(most).u16(u16::try_from(pattern.len()).unwrap()).padded(pattern.as_bytes());
            talk.send(request);
        }
    }

    fn glyph_cursor(talk: &mut Talk<'_>, number: u32, (source, mask): (u32, u32), (shape, outline): (u16, u16)) {
        let source = talk.id(source);
        let mask = if mask == 0 { 0 } else { talk.id(mask) };
        let request = talk.request(94, 0).u32(talk.id(number)).u32(source).u32(mask).u16(shape).u16(outline);
        let request = [0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF].into_iter().fold(request, Request::u16);
        talk.send(request);
    }

    fn cursors(talk: &mut Talk<'_>) {
        open(talk, 1, "cursor");
        // (番号, (形の字形, 型の字形), (形の字, 型の字))。同じ番号の二度目、無い字形、範囲の外の字を含む。
        for (number, fonts, characters) in [
            (2, (1, 1), (68, 69)),
            (2, (1, 1), (68, 69)),
            (3, (9, 1), (68, 69)),
            (3, (1, 9), (68, 69)),
            (3, (1, 1), (154, 69)),
            (3, (1, 1), (68, 154)),
            (3, (1, 0), (153, 9999)),
        ] {
            glyph_cursor(talk, number, fonts, characters);
        }
        for cursor in [talk.id(2), talk.id(9)] {
            let request = talk.request(1, 0).u32(talk.id(cursor & 1 | 4)).u32(talk.root).i16(0).i16(0).u16(5).u16(5).u16(0).u16(0).u32(0).u32(0x4000).u32(cursor);
            talk.send(request);
        }
        for number in [2, 2, 1] {
            on(talk, 95, number);
        }
        on(talk, 46, 1);
        on(talk, 46, 1);
    }

    fn pixmap(talk: &mut Talk<'_>, number: u32, depth: u8, drawable: u32, (width, height): (u16, u16)) {
        let request = talk.request(53, depth).u32(talk.id(number)).u32(drawable).u16(width).u16(height);
        talk.send(request);
    }

    fn image(talk: &mut Talk<'_>, format: u8, (drawable, context): (u32, u32), (left_pad, depth): (u8, u8), length: usize) {
        let request = talk.request(72, format).u32(talk.id(drawable)).u32(talk.id(context)).u16(5).u16(3).i16(0).i16(0).u8(left_pad).u8(depth).u16(0);
        let request = request.padded(&vec![0; length]);
        talk.send(request);
    }

    fn pixmaps(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
        let window = talk.id(1);
        let missing = talk.id(9);
        // 同じ番号の二度目、無い深さ、幅 0、無い drawable を含む。
        for (number, depth, drawable, size) in [(2, 24, window, (5, 3)), (3, 1, window, (5, 3)), (2, 24, window, (5, 3)), (4, 3, window, (5, 3)), (4, 24, window, (0, 3)), (4, 24, missing, (5, 3))] {
            pixmap(talk, number, depth, drawable, size);
        }
        for number in [2, 3, 9] {
            on(talk, 14, number);
        }
        for (context, drawable) in [(5, 2), (6, 3)] {
            let request = talk.request(55, 0).u32(talk.id(context)).u32(talk.id(drawable)).u32(0);
            talk.send(request);
        }
        // tile は GC と同じ深さ、stipple は深さ 1。
        for (context, bit, value) in [(5, 10, 2), (5, 10, 3), (5, 11, 3), (5, 11, 2), (5, 10, 9), (6, 10, 3)] {
            let request = talk.request(56, 0).u32(talk.id(context)).u32(1 << bit).u32(talk.id(value));
            talk.send(request);
        }
        // (形式, (drawable, GC), (左の詰め, 深さ), 長さ)
        for (format, on, shape, length) in [
            (2, (2, 5), (0, 24), 60),
            (2, (2, 5), (0, 24), 56),
            (2, (2, 5), (1, 24), 60),
            (2, (2, 5), (0, 1), 12),
            (2, (3, 6), (0, 1), 12),
            (0, (2, 5), (0, 1), 12),
            (0, (2, 5), (30, 1), 24),
            (0, (3, 6), (0, 24), 12),
            (3, (2, 5), (0, 24), 60),
            (2, (2, 6), (0, 24), 60),
        ] {
            image(talk, format, on, shape, length);
        }
        // 背景の pixmap は窓と同じ深さ。
        for (number, value) in [(7, 2), (8, 3), (8, 9)] {
            let request = talk.request(1, 0).u32(talk.id(number)).u32(talk.root).i16(0).i16(0).u16(5).u16(5).u16(0).u16(0).u32(0).u32(1).u32(talk.id(value));
            talk.send(request);
        }
        for number in [2, 2, 3] {
            on(talk, 54, number);
        }
    }

    fn clip(talk: &mut Talk<'_>, ordering: u8, context: u32, rects: &[i16]) {
        let request = talk.request(59, ordering).u32(talk.id(context)).i16(1).i16(2);
        let request = rects.iter().fold(request, |request, &value| request.i16(value));
        talk.send(request);
    }

    fn clips(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 0, 0, 100, 100, 0, 0));
        let request = talk.request(55, 0).u32(talk.id(2)).u32(talk.id(1)).u32(0);
        talk.send(request);
        for ordering in 0..5 {
            clip(talk, ordering, 2, &[0, 0, 10, 10, 20, 0, 10, 10, 0, 20, 10, 10]);
            clip(talk, ordering, 2, &[0, 20, 10, 10, 0, 0, 10, 10]);
            clip(talk, ordering, 2, &[20, 0, 10, 10, 0, 0, 10, 10]);
            clip(talk, ordering, 2, &[0, 0, 10, 10, 0, 5, 10, 10]);
        }
        clip(talk, 0, 2, &[]);
        clip(talk, 0, 2, &[1, 2, 3]);
        clip(talk, 0, 2, &[1, 2]);
        clip(talk, 0, 9, &[]);
    }

    /// 子をまとめて見せる時の知らせと `Expose` の順。
    fn subwindows(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 10, 10, 200, 100, 0, EXPOSURE | SUBSTRUCTURE));
        create(talk, (2, 1, 5, 5, 60, 40, 1, EXPOSURE | STRUCTURE));
        create(talk, (3, 1, 30, 20, 60, 40, 1, EXPOSURE | STRUCTURE));
        create(talk, (4, 1, 100, 20, 60, 40, 1, EXPOSURE));
        create(talk, (5, 2, 2, 2, 20, 20, 0, EXPOSURE));
        on(talk, 8, 3);
        on(talk, 9, 1);
        talk.sync();
        on(talk, 9, 2);
        on(talk, 8, 1);
        talk.sync();
        on(talk, 9, 1);
        for number in [2, 3, 4] {
            on(talk, 10, number);
        }
        talk.sync();
        on(talk, 9, 1);
        on(talk, 9, 9);
    }

    #[test]
    fn font_names_match_xvfb() {
        compare(Order::Little, names);
        compare(Order::Big, names);
    }

    #[test]
    fn cursors_match_xvfb() {
        compare(Order::Little, cursors);
    }

    #[test]
    fn pixmaps_match_xvfb() {
        compare(Order::Little, pixmaps);
        compare(Order::Big, pixmaps);
    }

    #[test]
    fn clip_rectangles_match_xvfb() {
        compare(Order::Little, clips);
        compare(Order::Big, clips);
    }

    #[test]
    fn mapping_all_children_matches_xvfb() {
        compare(Order::Little, subwindows);
        compare(Order::Big, subwindows);
    }

    #[test]
    fn fonts_match_xvfb() {
        compare(Order::Little, fonts);
        compare(Order::Big, fonts);
    }

    #[test]
    fn atoms_match_xvfb() {
        compare(Order::Little, atoms);
        compare(Order::Big, atoms);
    }

    #[test]
    fn errors_match_xvfb() {
        compare(Order::Little, errors);
    }

    #[test]
    fn windows_and_exposures_match_xvfb() {
        compare(Order::Little, windows);
        compare(Order::Big, windows);
    }

    #[test]
    fn properties_match_xvfb() {
        compare(Order::Little, properties);
        compare(Order::Big, properties);
    }

    const ENTER_LEAVE: u32 = (1 << 4) | (1 << 5);
    const MOTION: u32 = 1 << 6;

    /// 出入りと動きを選んだ、入れ子と兄弟のウィンドウの上を動く。
    fn crossings(talk: &mut Talk<'_>) {
        let all = ENTER_LEAVE | MOTION;
        create(talk, (1, 0, 100, 100, 300, 200, 2, all));
        create(talk, (2, 1, 20, 20, 120, 100, 1, all));
        create(talk, (3, 2, 10, 10, 50, 40, 0, all | PRESS | RELEASE));
        create(talk, (4, 1, 160, 20, 100, 100, 0, all | PRESS));
        create(talk, (5, 4, 10, 10, 30, 30, 0, 0));
        for number in [2, 3, 4, 5, 1] {
            on(talk, 8, number);
        }
        talk.sync();
        for (x, y) in [(140, 140), (125, 190), (290, 130), (280, 140), (110, 250), (900, 700), (140, 140)] {
            talk.click(x, y);
        }
        // ポインタの下のウィンドウが消えたり現れたりしても、出入りを知らせる。
        on(talk, 10, 3);
        talk.sync();
        on(talk, 8, 3);
        talk.sync();
        on(talk, 4, 2);
        talk.sync();
        on(talk, 4, 1);
    }

    /// キーの割り当てを聞き、入れ子のウィンドウの上で打つ。
    fn keys(talk: &mut Talk<'_>) {
        for (first, count) in [(8, 248), (38, 3), (255, 1), (9, 0), (7, 1), (200, 100)] {
            let request = talk.request(101, 0).u8(first).u8(count).u16(0);
            talk.send(request);
        }
        let request = talk.request(119, 0);
        talk.send(request);
        const KEYS: u32 = 3;
        create(talk, (1, 0, 400, 300, 300, 200, 2, KEYS));
        create(talk, (2, 1, 50, 50, 150, 100, 1, 0));
        create(talk, (3, 2, 10, 10, 50, 40, 0, KEYS & 1));
        for number in [2, 3, 1] {
            on(talk, 8, number);
        }
        talk.sync();
        let every: String = (b' '..=b'~').map(char::from).collect();
        talk.click(520, 420);
        talk.type_text(&every);
        // 押下だけを選んだウィンドウの上では、離したことは親が受ける。
        talk.click(470, 370);
        talk.type_text("aB");
        talk.click(900, 700);
        talk.type_text("z");
    }

    #[test]
    fn keyboard_matches_xvfb() {
        compare(Order::Little, keys);
        compare(Order::Big, keys);
    }

    /// 重なり合うウィンドウを、ポインタのある所 (画面の中央) の近くで出し入れする。
    #[test]
    fn crossing_events_match_xvfb() {
        compare(Order::Little, crossings);
        compare(Order::Big, crossings);
    }

    #[test]
    fn shuffled_windows_under_the_pointer_match_xvfb() {
        for seed in 1..=40_u32 {
            compare(Order::Little, |talk| {
                let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(ENTER_LEAVE);
                talk.send(request);
                stacked(talk, seed.wrapping_mul(1_640_531));
            });
        }
    }

    /// 画面の中央を覆いうるウィンドウを作り、順不同に見せたり隠したり捨てたりする。
    fn stacked(talk: &mut Talk<'_>, seed: u32) {
        let mut dice = Dice(seed);
        for number in 1..=8 {
            let parent = if dice.below(2) == 0 { 0 } else { dice.below(number) };
            let (x, y) = if parent == 0 { (i16::try_from(dice.below(30)).unwrap().wrapping_add(480), i16::try_from(dice.below(30)).unwrap().wrapping_add(350)) } else { (dice.near(30), dice.near(30)) };
            let size = |dice: &mut Dice| u16::try_from(dice.below(60).wrapping_add(10)).unwrap();
            let (width, height) = (size(&mut dice), size(&mut dice));
            create(talk, (number, parent, x, y, width, height, 1, ENTER_LEAVE | EXPOSURE));
        }
        for _ in 0..40 {
            let number = dice.below(8).wrapping_add(1);
            on(talk, if dice.below(3) == 0 { 10 } else { 8 }, number);
        }
    }

    /// 選択の持ち主を移し、古い持ち主のウィンドウを捨てる。二つ目の接続は無いので、知らせは持ち主を外す時に届く。
    fn selections(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 10, 10, 50, 50, 0, 0));
        create(talk, (2, 0, 70, 10, 50, 50, 0, 0));
        let (first, second) = (talk.id(1), talk.id(2));
        // PRIMARY (1) と SECONDARY (2)。
        for (window, atom, time) in [
            (0, 1, 0),
            (first, 1, 0),
            (second, 1, 0),
            (first, 1, 1),
            (first, 2, 0),
            (0, 1, 0),
            (first, 1, 0),
            (first, 9999, 0),
            (5, 1, 0),
        ] {
            let request = talk.request(22, 0).u32(window).u32(atom).u32(time);
            talk.send(request);
            ask_owner(talk, 1);
            ask_owner(talk, 2);
        }
        ask_owner(talk, 0);
        ask_owner(talk, 9999);
        on(talk, 4, 1);
        ask_owner(talk, 1);
        ask_owner(talk, 2);
    }

    fn ask_owner(talk: &mut Talk<'_>, atom: u32) {
        let request = talk.request(23, 0).u32(atom);
        talk.send(request);
    }

    /// 重なる子と孫の上の点を、ポインタと座標の変換で聞く。
    fn positions(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 100, 100, 300, 200, 2, 0));
        create(talk, (2, 1, 20, 20, 120, 100, 3, 0));
        create(talk, (3, 1, 60, 40, 120, 100, 0, 0));
        create(talk, (4, 2, 5, 5, 40, 30, 1, 0));
        create(talk, (5, 1, 0, 0, 300, 200, 0, 0));
        for number in [1, 2, 3, 4] {
            on(talk, 8, number);
        }
        let windows = [talk.root, talk.id(1), talk.id(2), talk.id(3), talk.id(4), talk.id(5)];
        for (x, y) in [(5, 5), (125, 125), (131, 131), (170, 150), (250, 250), (399, 299)] {
            talk.click(x, y);
            for window in windows {
                let request = talk.request(38, 0).u32(window);
                talk.send(request);
                for destination in [talk.root, talk.id(1), talk.id(2)] {
                    let request = talk.request(40, 0).u32(window).u32(destination).i16(x.wrapping_sub(100)).i16(y.wrapping_sub(100));
                    talk.send(request);
                }
            }
            // 次の入力は別の接続から届くので、ここまでの要求が済むのを待つ。
            talk.sync();
        }
        for window in [0, 5] {
            let request = talk.request(38, 0).u32(window);
            talk.send(request);
            let request = talk.request(40, 0).u32(talk.root).u32(window).i16(0).i16(0);
            talk.send(request);
        }
    }

    /// 属性を指定して作り、変え、見せた状態と一緒に聞く。
    fn window_attributes(talk: &mut Talk<'_>) {
        create(talk, (1, 0, 10, 10, 100, 100, 0, EXPOSURE));
        create(talk, (2, 1, 10, 10, 20, 20, 0, 0));
        // InputOnly。
        let request = talk.request(1, 0).u32(talk.id(3)).u32(talk.id(1)).i16(0).i16(0).u16(5).u16(5).u16(0).u16(2).u32(0).u32(0x200).u32(1);
        talk.send(request);
        // bit-gravity・win-gravity・backing-store・planes・pixel・save-under・do-not-propagate。
        let request = talk.request(2, 0).u32(talk.id(2)).u32(0x15F0).u32(3).u32(9).u32(2).u32(0x1234).u32(0x56).u32(1).u32(0x4F);
        talk.send(request);
        let windows = [talk.root, talk.id(1), talk.id(2), talk.id(3), 0];
        for number in [0, 2, 1] {
            if number != 0 {
                on(talk, 8, number);
            }
            for window in windows {
                let request = talk.request(3, 0).u32(window);
                talk.send(request);
            }
        }
    }

    /// pixmap の形のカーソルを、誤る組と合わせて作る。
    fn shaped_cursors(talk: &mut Talk<'_>) {
        let root = talk.root;
        pixmap(talk, 1, 1, root, (16, 8));
        pixmap(talk, 2, 1, root, (16, 8));
        pixmap(talk, 3, 1, root, (8, 8));
        pixmap(talk, 4, 24, root, (16, 8));
        let [plain, same, narrow, deep] = [1, 2, 3, 4].map(|number| talk.id(number));
        for (number, source, mask, x, y) in [
            (10, plain, 0, 0, 0),
            (11, plain, same, 16, 8),
            (12, plain, same, 17, 0),
            (13, plain, same, 0, 9),
            (14, deep, 0, 0, 0),
            (15, plain, deep, 0, 0),
            (16, plain, narrow, 0, 0),
            (17, 0, 0, 0, 0),
            (18, plain, 5, 0, 0),
            (1, plain, 0, 0, 0),
        ] {
            let request = talk.request(93, 0).u32(talk.id(number)).u32(source).u32(mask).u16(0).u16(0).u16(0).u16(u16::MAX).u16(u16::MAX).u16(u16::MAX).u16(x).u16(y);
            talk.send(request);
        }
        // 作れたものは捨てられる。
        for number in [10, 11, 12] {
            on(talk, 95, number);
        }
    }

    #[test]
    fn shaped_cursors_match_xvfb() {
        compare(Order::Little, shaped_cursors);
        compare(Order::Big, shaped_cursors);
    }

    /// pixmap の画素を書き、写し、読み戻す。
    fn pictures(talk: &mut Talk<'_>) {
        let root = talk.root;
        for number in [1, 2] {
            pixmap(talk, number, 24, root, (16, 8));
        }
        let (first, second) = (talk.id(1), talk.id(2));
        // 前景 0x00336699 の GC と、xor の GC。
        let request = talk.request(55, 0).u32(talk.id(3)).u32(first).u32(0x4).u32(0x0033_6699);
        talk.send(request);
        let request = talk.request(55, 0).u32(talk.id(4)).u32(first).u32(0x5).u32(6).u32(0x00FF_00FF);
        talk.send(request);
        let [plain, xor] = [3, 4].map(|number| talk.id(number));
        for drawable in [first, second] {
            let request = talk.request(70, 0).u32(drawable).u32(plain).i16(0).i16(0).u16(16).u16(8);
            talk.send(request);
        }
        let request = talk.request(70, 0).u32(first).u32(xor).i16(2).i16(1).u16(5).u16(3).i16(4).i16(2).u16(30).u16(30);
        talk.send(request);
        ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
        ask_image(talk, first, (3, 2), (4, 4), 0x0000_FF00);
        // 端をはみ出る画像。
        for (context, x, y) in [(plain, 13, 6), (xor, -1, -1)] {
            let request = talk.request(72, 2).u32(first).u32(context).u16(4).u16(3).i16(x).i16(y).u8(0).u8(24).u16(0);
            let request = (1..=12_u32).fold(request, |request, pixel| request.u32(pixel.wrapping_mul(0x0001_0305)));
            talk.send(request);
        }
        ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
        // 写し元をはみ出る写し、写し先をはみ出る写し、同じ pixmap の中の重なる写し。
        for (from, to, fx, fy, tx, ty, width, height) in
            [(first, second, 12, 4, 1, 1, 8, 8), (first, second, 0, 0, 12, 5, 8, 8), (first, first, 0, 0, 3, 2, 10, 5), (second, second, -2, -1, 0, 0, 6, 4)]
        {
            let request = talk.request(62, 0).u32(from).u32(to).u32(plain).i16(fx).i16(fy).i16(tx).i16(ty).u16(width).u16(height);
            talk.send(request);
        }
        ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
        ask_image(talk, second, (0, 0), (16, 8), u32::MAX);
        // 誤り: 外を読む、無い drawable、知らない形式。
        ask_image(talk, first, (10, 0), (7, 1), u32::MAX);
        ask_image(talk, 5, (0, 0), (1, 1), u32::MAX);
        let request = talk.request(73, 3).u32(first).i16(0).i16(0).u16(1).u16(1).u32(u32::MAX);
        talk.send(request);
        let request = talk.request(62, 0).u32(first).u32(5).u32(plain).i16(0).i16(0).i16(0).i16(0).u16(1).u16(1);
        talk.send(request);
    }

    fn ask_image(talk: &mut Talk<'_>, drawable: u32, (x, y): (i16, i16), (width, height): (u16, u16), planes: u32) {
        let request = talk.request(73, 2).u32(drawable).i16(x).i16(y).u16(width).u16(height).u32(planes);
        talk.send(request);
    }

    #[test]
    fn pixmap_contents_match_xvfb() {
        compare(Order::Little, pictures);
        compare(Order::Big, pictures);
    }

    /// 旗と値を指定して形を変える。
    fn configure(talk: &mut Talk<'_>, number: u32, chosen: u16, values: &[u32]) {
        let request = talk.request(12, 0).u32(talk.id(number)).u16(chosen).u16(0);
        let request = values.iter().fold(request, |request, &value| request.u32(value));
        talk.send(request);
    }

    /// 重なる兄弟と gravity の違う子を持つウィンドウを、動かし、広げ、積み直す。
    fn configured(talk: &mut Talk<'_>) {
        let watch = EXPOSURE | STRUCTURE | SUBSTRUCTURE;
        create(talk, (1, 0, 50, 50, 200, 150, 2, watch));
        create(talk, (2, 1, 10, 10, 80, 60, 1, watch));
        create(talk, (3, 1, 50, 40, 80, 60, 0, watch));
        create(talk, (4, 1, 150, 100, 30, 30, 0, watch));
        create(talk, (5, 0, 300, 50, 100, 100, 0, watch));
        // win-gravity: 2 は SouthEast、3 は Static、4 は Unmap。
        for (number, gravity) in [(2, 9), (3, 10), (4, 0)] {
            let request = talk.request(2, 0).u32(talk.id(number)).u32(0x20).u32(gravity);
            talk.send(request);
        }
        for number in [1, 2, 3, 4, 5] {
            on(talk, 8, number);
        }
        talk.sync();
        let minus = u32::from(u16::MAX);
        // 動かす、同じ値、広げる、縮める、縁。
        configure(talk, 1, 0x3, &[80, 70]);
        configure(talk, 1, 0x3, &[80, 70]);
        configure(talk, 1, 0xC, &[260, 190]);
        configure(talk, 1, 0xC, &[170, 120]);
        configure(talk, 1, 0x10, &[5]);
        configure(talk, 1, 0x1F, &[minus, minus, 220, 160, 1]);
        talk.sync();
        // 積み方: 上、下、兄弟の上と下、TopIf・BottomIf・Opposite。
        let [second, third] = [2, 3].map(|number| talk.id(number));
        for (number, chosen, values) in [
            (2, 0x40, vec![0]),
            (2, 0x40, vec![0]),
            (2, 0x40, vec![1]),
            (2, 0x60, vec![third, 0]),
            (2, 0x60, vec![third, 1]),
            (2, 0x40, vec![2]),
            (2, 0x40, vec![3]),
            (2, 0x40, vec![4]),
            (2, 0x40, vec![4]),
            (3, 0x60, vec![second, 2]),
            (3, 0x60, vec![second, 3]),
            (3, 0x60, vec![second, 4]),
        ] {
            configure(talk, number, chosen, &values);
        }
        talk.sync();
        // bit-gravity を SouthEast・Center・Static にして大きさを変える。
        for gravity in [9, 5, 10, 1] {
            let request = talk.request(2, 0).u32(talk.id(5)).u32(0x10).u32(gravity);
            talk.send(request);
            configure(talk, 5, 0xF, &[310, 60, 140, 130]);
            configure(talk, 5, 0xF, &[300, 50, 100, 100]);
        }
        // 誤り: 兄弟だけ、知らない積み方、大きさ 0、子でない兄弟、無い窓。
        let fifth = talk.id(5);
        configure(talk, 2, 0x20, &[third]);
        configure(talk, 2, 0x40, &[5]);
        configure(talk, 2, 0x4, &[0]);
        configure(talk, 2, 0x60, &[fifth, 0]);
        configure(talk, 9, 0x1, &[0]);
        configure(talk, 2, 0x80, &[0]);
    }

    #[test]
    fn configured_windows_match_xvfb() {
        compare(Order::Little, configured);
        compare(Order::Big, configured);
    }

    #[test]
    fn window_attributes_match_xvfb() {
        compare(Order::Little, window_attributes);
        compare(Order::Big, window_attributes);
    }

    #[test]
    fn selection_owners_match_xvfb() {
        compare(Order::Little, selections);
        compare(Order::Big, selections);
    }

    #[test]
    fn pointer_and_coordinates_match_xvfb() {
        compare(Order::Little, positions);
        compare(Order::Big, positions);
    }

    #[test]
    fn button_events_match_xvfb() {
        compare(Order::Little, clicks);
    }

    /// 決まった種の乱数の列 (xorshift)。
    struct Dice(u32);

    impl Dice {
        fn below(&mut self, limit: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0.checked_rem(limit).unwrap()
        }

        /// `least` から `least + spread - 1` の長さ。
        fn length(&mut self, least: u32, spread: u32) -> u16 {
            u16::try_from(self.below(spread).wrapping_add(least)).unwrap()
        }

        fn near(&mut self, limit: u32) -> i16 {
            i16::try_from(self.below(limit)).unwrap().wrapping_sub(10)
        }
    }

    /// 重なり合うウィンドウを作り、順不同に見せたり隠したり捨てたりする。
    /// 乱数で作るウィンドウの位置の幅、大きさの最小と幅。
    struct Spread {
        events: u32,
        at: (u32, u32),
        least: u32,
        size: (u32, u32),
    }

    fn scatter(talk: &mut Talk<'_>, dice: &mut Dice, (number, parent): (u32, u32), spread: Spread) {
        let border = u16::try_from(dice.below(3)).unwrap();
        let (width, height) = (dice.length(spread.least, spread.size.0), dice.length(spread.least, spread.size.1));
        create(talk, (number, parent, dice.near(spread.at.0), dice.near(spread.at.1), width, height, border, spread.events));
    }

    fn shuffle(talk: &mut Talk<'_>, seed: u32) {
        let mut dice = Dice(seed);
        let mut alive: Vec<u32> = Vec::new();
        let mut next = 1;
        for _ in 0..60 {
            let chosen = dice.below(10);
            let picked = (!alive.is_empty()).then(|| alive[usize::try_from(dice.below(u32::try_from(alive.len()).unwrap())).unwrap()]);
            match (chosen, picked) {
                (0..=2, _) | (_, None) => {
                    let parent = if dice.below(2) == 0 { 0 } else { picked.unwrap_or(0) };
                    scatter(talk, &mut dice, (next, parent), Spread { events: EXPOSURE | STRUCTURE, at: (100, 80), least: 1, size: (80, 60) });
                    alive.push(next);
                    next = next.wrapping_add(1);
                }
                (3..=6, Some(number)) => on(talk, 8, number),
                (7 | 8, Some(number)) => on(talk, 10, number),
                (_, Some(number)) => {
                    // 子孫も捨てられるので、残ったものは問い合わせで分かる。
                    on(talk, 4, number);
                    alive.retain(|alive| *alive != number);
                }
            }
        }
    }

    /// gravity の違うウィンドウを、親子と兄弟で重ねて開く。
    fn plant(talk: &mut Talk<'_>, dice: &mut Dice, count: u32) {
        for number in 1..=count {
            let parent = if number <= 2 { 0 } else { dice.below(number.wrapping_sub(1)).wrapping_add(1) };
            scatter(talk, dice, (number, parent), Spread { events: EXPOSURE | STRUCTURE | VISIBILITY, at: (60, 50), least: 10, size: (90, 70) });
            // bit-gravity と win-gravity。
            let request = talk.request(2, 0).u32(talk.id(number)).u32(0x30).u32(dice.below(11)).u32(dice.below(11));
            talk.send(request);
            on(talk, 8, number);
        }
    }

    /// 重なる木に、位置・大きさ・縁・積み順の配置換えと開け閉めを続けて送る。
    fn rearrange(talk: &mut Talk<'_>, seed: u32) {
        let mut dice = Dice(seed);
        let count = 7_u32;
        plant(talk, &mut dice, count);
        talk.sync();
        for _ in 0..40 {
            let number = dice.below(count).wrapping_add(1);
            let small = dice.below(120).wrapping_add(1);
            let place = dice.below(80);
            match dice.below(9) {
                0 => configure(talk, number, 0x3, &[place, small]),
                1 | 2 => configure(talk, number, 0xC, &[small, place.wrapping_add(1)]),
                3 => configure(talk, number, 0xF, &[place, small, small, place.wrapping_add(1)]),
                4 => configure(talk, number, 0x10, &[dice.below(6)]),
                5 => configure(talk, number, 0x40, &[dice.below(5)]),
                6 => {
                    let sibling = talk.id(dice.below(count).wrapping_add(1));
                    configure(talk, number, 0x60, &[sibling, dice.below(5)]);
                }
                7 => on(talk, 10, number),
                _ => on(talk, 8, number),
            }
        }
    }

    /// `SendEvent` の要求。`event` の 4 バイト目からを `fields` で書く。
    fn send(talk: &mut Talk<'_>, (propagate, destination, mask): (u8, u32, u32), (code, format): (u8, u8), fields: &[u32]) {
        let mut request = talk.request(25, propagate).u32(destination).u32(mask).u8(code).u8(format).u16(0);
        for at in 0..7 {
            request = request.u32(fields.get(at).copied().unwrap_or(0));
        }
        talk.send(request);
    }

    /// 重なる木のあちこちに出来事を送り、選ぶ接続・伝える先・誤りを比べる。
    fn sent(talk: &mut Talk<'_>) {
        // 2 と 3 は画面の中央にあるポインタの下。
        create(talk, (1, 0, 0, 0, 1000, 700, 0, PRESS));
        create(talk, (2, 1, 100, 100, 800, 500, 0, KEY));
        create(talk, (3, 2, 100, 100, 600, 300, 0, 0));
        create(talk, (4, 0, 0, 0, 10, 10, 0, PROPERTY));
        for number in [1, 2, 3] {
            on(talk, 8, number);
        }
        talk.sync();
        let [first, third, fourth] = [1, 3, 4].map(|number| talk.id(number));
        let client = [fourth, 40, 1, 2, 3, 4, 5];
        for format in [8, 16, 32] {
            send(talk, (0, fourth, 0), (33, format), &client);
        }
        // 選ぶ人の有無と、親へ伝えるかどうか。最上位の旗は付け直される。
        for (propagate, destination, mask) in [
            (0, third, KEY),
            (1, third, KEY),
            (1, third, PRESS),
            (1, third, KEY | PRESS),
            (1, third, PROPERTY),
            (1, third, 0),
            (0, fourth, PROPERTY),
            (0, fourth, KEY),
            (0, 0, 0),
            (1, 0, PRESS),
            (0, 1, 0),
            (1, 1, KEY),
        ] {
            send(talk, (propagate, destination, mask), (0xA1, 32), &client);
        }
        // 3 が押した出来事を親へ伝えないようにする (CWDontPropagate)。
        let request = talk.request(2, 0).u32(third).u32(0x1000).u32(KEY);
        talk.send(request);
        let key = [9, first, third, 0, 0x0003_0004, 0x0005_0006, 0x0107];
        for (mask, event) in [(KEY, (2, 7)), (KEY | PRESS, (4, 1))] {
            send(talk, (1, third, mask), event, &key);
        }
        // 中核の出来事の全部。
        for code in 2..=34 {
            send(talk, (0, fourth, 0), (code, 32), &[fourth, fourth, 3, 4, 5, 6, 7]);
        }
        // 誤り: 種類、幅、旗、届ける先、伝えるかの値、長さ。
        for (to, event) in [
            ((0, fourth, 0), (1, 0)),
            ((0, fourth, 0), (35, 0)),
            ((0, fourth, 0), (33, 24)),
            ((0, fourth, 0x0200_0000), (33, 32)),
            ((2, 12345, 0), (33, 32)),
            ((2, fourth, 0), (33, 32)),
        ] {
            send(talk, to, event, &[]);
        }
        let request = talk.request(25, 0).u32(fourth).u32(0);
        talk.send(request);
    }

    #[test]
    fn sent_events_match_xvfb() {
        compare(Order::Little, sent);
    }

    /// 大きい順の接続は、Xorg が使わない欄を書き換えるので、中身の全部が決まる `ClientMessage` だけを比べる。
    #[test]
    fn sent_client_messages_match_xvfb_in_big_order() {
        compare(Order::Big, |talk| {
            create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
            let window = talk.id(1);
            for format in [8, 16, 32] {
                send(talk, (0, window, 0), (33, format), &[window, 40, 0x0102_0304, 2, 3, 4, 5]);
            }
        });
    }

    #[test]
    fn rearranged_windows_match_xvfb() {
        for seed in 1..=250_u32 {
            let order = if seed % 2 == 0 { Order::Big } else { Order::Little };
            compare(order, |talk| rearrange(talk, seed.wrapping_mul(2_654_435)));
        }
    }

    #[test]
    fn shuffled_windows_match_xvfb() {
        for seed in 1..=40_u32 {
            compare(Order::Little, |talk| shuffle(talk, seed.wrapping_mul(2_654_435)));
        }
    }
}
