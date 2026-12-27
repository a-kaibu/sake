//! バスの認証と配送を本物の dbus-daemon と比べる: 同じ操作の列を両方に送り、どの接続に何が届くかを比べる。
//!
//! dbus-daemon が要る (Debian・Ubuntu の dbus)。

#![cfg(target_os = "linux")]

#[cfg(test)]
mod peer;

#[cfg(test)]
#[path = "bus/ops.rs"]
mod ops;

#[cfg(test)]
mod compared {
    use std::fmt::Write as _;
    use std::io::{Read as _, Write as _};
    use std::net::Shutdown;
    use std::os::unix::fs::MetadataExt as _;
    use std::os::unix::net::UnixStream;

    use proptest::prelude::*;
    use sake_dbus::Endian;
    use sake_dbus::bus::{Bus, Peer};
    use sake_dbus::message::{self, Kind, Message};
    use sake_dbus::names::BusName;
    use sake_dbus::value::{Atom, Value};

    use crate::ops::{CLIENTS, Op, built, operation};
    use crate::peer::{Daemon, Link, bus_call, deterministic, line, sample};

    fn user() -> u32 {
        std::fs::metadata("/proc/self").unwrap().uid()
    }

    fn hex(number: u32) -> String {
        let mut found = String::new();
        for byte in number.to_string().bytes() {
            write!(found, "{byte:02x}").unwrap();
        }
        found
    }

    /// 認証の一行の候補。
    fn auth_line() -> impl Strategy<Value = String> {
        let claim = prop_oneof![Just(hex(user())), Just(hex(user().wrapping_add(1))), Just("zz".to_owned()), Just(String::new())];
        let command = prop_oneof![
            Just("AUTH"),
            Just("AUTH EXTERNAL"),
            Just("AUTH ANONYMOUS"),
            Just("DATA"),
            Just("BEGIN"),
            Just("CANCEL"),
            Just("ERROR"),
            Just("HELLO"),
        ];
        (command, claim).prop_map(|(command, claim)| if claim.is_empty() { command.to_owned() } else { format!("{command} {claim}") })
    }

    /// 返事の始めの語 (バスの番号と誤りの文は比べない)。
    fn word(reply: &str) -> String {
        if reply.starts_with("REJECTED") { reply.to_owned() } else { reply.split(' ').next().unwrap().to_owned() }
    }

    #[test]
    fn authentication_answers_like_the_daemon() {
        let daemon = Daemon::start();
        let mut runner = deterministic();
        let strategy = proptest::collection::vec(auth_line(), 1..6);
        for _ in 0..300 {
            let lines = sample(&mut runner, &strategy);
            let mut stream = UnixStream::connect(&daemon.path).unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
            stream.write_all(b"\0").unwrap();
            let mut bus = Bus::new(user(), 1);
            let peer = bus.connect();
            bus.receive(peer, b"\0").unwrap().unwrap();
            for sent in &lines {
                let bytes = format!("{sent}\r\n");
                let ours = bus.receive(peer, bytes.as_bytes()).unwrap();
                let reply = String::from_utf8(bus.take(peer)).unwrap();
                stream.write_all(bytes.as_bytes()).unwrap();
                if sent.starts_with("BEGIN") {
                    // 返事は無い。受け付けた後は伝文が始まり、早すぎれば切られる。
                    if ours.is_ok() {
                        break;
                    }
                    assert_eq!(stream.read(&mut [0]).unwrap(), 0, "{lines:?}");
                    break;
                }
                assert_eq!(word(reply.trim_end()), word(&line(&mut stream)), "{sent} in {lines:?}");
            }
        }
    }

    /// 比べる形: バスの番号・誤りの文・名前の並びの順は、バスごとに違ってよい。同期の呼び出しとその返事は除く。
    fn comparable(mut message: Message) -> Option<Message> {
        if matches!(&message.kind, Kind::Call { member, .. } if member.as_str() == "GetId") {
            return None;
        }
        let from_bus = message.sender.as_ref().is_some_and(|sender| sender.as_str() == "org.freedesktop.DBus");
        if from_bus {
            message.serial = 1;
            match (&message.kind, message.body.as_mut_slice()) {
                (Kind::Error { .. }, _) => message.body.clear(),
                (Kind::Return { .. }, [Value::Atom(Atom::String(guid))]) if guid.len() == 32 => return None,
                (Kind::Return { .. }, [Value::Array(names)]) => {
                    let mut sorted = names.values().to_vec();
                    sorted.sort_by_key(|name| format!("{name:?}"));
                    message.body = vec![Value::Struct(sorted)];
                }
                _ => {}
            }
        }
        Some(message)
    }

    /// 二つのバスの、同じ番号の接続。
    struct Client {
        theirs: Link,
        ours: Peer,
        /// 受け取った、まだ応えていない呼び出し (送り手と番号)。
        asked: Vec<(BusName, u32)>,
        /// こちらのバスから取り出して、まだ比べていないバイト。
        pending: Vec<u8>,
    }

    struct Pair {
        daemon: Daemon,
        bus: Bus,
        clients: Vec<Client>,
    }

    impl Pair {
        fn connect(&mut self) -> Client {
            let theirs = Link::authenticated(&self.daemon);
            let ours = self.bus.connect();
            self.bus.receive(ours, format!("\0AUTH EXTERNAL {}\r\nBEGIN\r\n", hex(user())).as_bytes()).unwrap().unwrap();
            assert!(self.bus.take(ours).starts_with(b"OK "));
            Client { theirs, ours, asked: Vec::new(), pending: Vec::new() }
        }

        fn send(&mut self, at: usize, message: &Message) {
            let bytes = message.encode(Endian::Little).unwrap();
            self.clients[at].theirs.stream.write_all(&bytes).unwrap();
            self.bus.receive(self.clients[at].ours, &bytes).unwrap().unwrap();
        }

        /// `first` から順に、全ての接続に届いた伝文を比べる。
        fn check(&mut self, first: usize, context: &str) {
            for offset in 0..self.clients.len() {
                let at = first.checked_add(offset).unwrap().checked_rem(self.clients.len()).unwrap();
                let client = &mut self.clients[at];
                if client.theirs.name.as_str() == "org.freedesktop.DBus" {
                    continue;
                }
                let serial = client.theirs.next_serial();
                let sync = bus_call("GetId", serial);
                client.theirs.stream.write_all(&sync.encode(Endian::Little).unwrap()).unwrap();
                let mut theirs = Vec::new();
                loop {
                    let got = client.theirs.receive().unwrap_or_else(|| panic!("dbus-daemon が切った: {context}"));
                    if got.kind == (Kind::Return { reply_to: serial }) && got.sender.as_ref().is_some_and(|sender| sender.as_str() == "org.freedesktop.DBus") && got.destination.as_ref() == Some(&client.theirs.name) {
                        break;
                    }
                    if let (Kind::Call { .. }, Some(sender)) = (&got.kind, &got.sender)
                        && got.destination.as_ref() == Some(&client.theirs.name)
                    {
                        client.asked.push((sender.clone(), got.serial));
                    }
                    theirs.extend(comparable(got));
                }
                self.bus.receive(client.ours, &sync.encode(Endian::Little).unwrap()).unwrap().unwrap();
                let mut bytes = core::mem::take(&mut client.pending);
                bytes.extend(self.bus.take(client.ours));
                let mut ours = Vec::new();
                while !bytes.is_empty() {
                    let length = message::length(&bytes).unwrap().unwrap();
                    let got = message::decode(&bytes.drain(..length).collect::<Vec<_>>()).unwrap().unwrap();
                    if got.kind != (Kind::Return { reply_to: serial }) || got.destination.as_ref() != Some(&client.theirs.name) {
                        ours.extend(comparable(got));
                    }
                }
                assert_eq!(ours, theirs, "接続 {at}: {context}");
            }
        }

        fn hello(&mut self, at: usize) {
            let serial = self.clients[at].theirs.next_serial();
            self.send(at, &bus_call("Hello", serial));
            // 名前は本物の返事から知る。こちらの返事は `check` で比べる。
            let reply = self.clients[at].theirs.receive().unwrap();
            let [Value::Atom(Atom::String(name))] = reply.body.as_slice() else { panic!("Hello の返事: {reply:?}") };
            self.clients[at].theirs.name = BusName::new(name).unwrap();
            let ours = self.bus.take(self.clients[at].ours);
            let first = message::length(&ours).unwrap().unwrap();
            let got = message::decode(&ours[..first]).unwrap().unwrap();
            assert_eq!(comparable(got), comparable(reply));
            // 残り (NameAcquired など) は次の `check` で比べる。
            self.clients[at].pending = ours[first..].to_vec();
        }

        fn close(&mut self, at: usize) {
            let client = &mut self.clients[at];
            client.theirs.stream.shutdown(Shutdown::Write).unwrap();
            // バスが切るまで読めば、名前の引き渡しは済んでいる。
            client.theirs.stream.read_to_end(&mut Vec::new()).unwrap();
            client.theirs.name = BusName::new("org.freedesktop.DBus").unwrap();
            self.bus.disconnect(client.ours);
        }
    }

    fn run(ops: &[(usize, bool, Op)]) {
        let mut pair = Pair { daemon: Daemon::start(), bus: Bus::new(user(), 1), clients: Vec::new() };
        for at in 0..CLIENTS {
            let client = pair.connect();
            pair.clients.push(client);
            pair.hello(at);
            pair.check(at, "Hello");
        }
        for (step, (at, quiet, op)) in ops.iter().enumerate() {
            let context = format!("{step} 番目 ({at}, {op:?}) in {ops:?}");
            if matches!(op, Op::Reopen) {
                pair.close(*at);
                pair.check(*at, &context);
                pair.clients[*at] = pair.connect();
                pair.hello(*at);
            } else {
                let unique: Vec<String> = pair.clients.iter().map(|client| client.theirs.name.as_str().to_owned()).collect();
                let serial = pair.clients[*at].theirs.next_serial();
                let asked = if matches!(op, Op::Answer { .. }) { pair.clients[*at].asked.pop() } else { None };
                let mut sent = built(op, serial, &unique, asked.as_ref());
                // 返事を求めない旗。
                sent.flags |= u8::from(*quiet);
                pair.send(*at, &sent);
            }
            pair.check(*at, &context);
        }
    }

    #[test]
    fn the_bus_delivers_what_the_daemon_delivers() {
        // 長すぎる規則。
        run(&[(0, false, Op::Add(format!("arg0='{}'", "a".repeat(1030)))), (0, false, Op::Add(format!("arg0='{}'", "a".repeat(1000))))]);
        let mut runner = deterministic();
        let strategy = proptest::collection::vec(operation(), 1..40);
        for _ in 0..150 {
            run(&sample(&mut runner, &strategy));
        }
    }
}
