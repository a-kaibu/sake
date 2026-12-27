//! 同じプロセスの中のサービスが、バイト列でつないで `Hello` と `RequestName` を呼んだ接続と同じに扱われることを確かめる。

#[cfg(test)]
mod same {
    use proptest::prelude::*;
    use sake_dbus::Endian;
    use sake_dbus::bus::{Bus, Peer};
    use sake_dbus::message::{self, Kind, Message, NO_AUTO_START, NO_REPLY_EXPECTED};
    use sake_dbus::names::{BusName, Interface, Member, ObjectPath};
    use sake_dbus::value::{Atom, Value};

    const USER: u32 = 1000;
    const SERVICE: &str = "org.example.Service";

    fn path() -> ObjectPath {
        ObjectPath::new("/a").unwrap()
    }

    fn message(kind: Kind, flags: u8, serial: u32, destination: Option<&str>, body: Vec<Value>) -> Message {
        Message { kind, flags, serial, destination: destination.map(|name| BusName::new(name).unwrap()), sender: None, body }
    }

    fn call(interface: &str, member: &str, flags: u8, serial: u32, destination: &str, body: Vec<Value>) -> Message {
        let kind = Kind::Call { path: path(), interface: Some(Interface::new(interface).unwrap()), member: Member::new(member).unwrap() };
        message(kind, flags, serial, Some(destination), body)
    }

    fn driver(member: &str, serial: u32, body: Vec<Value>) -> Message {
        let kind = Kind::Call { path: ObjectPath::new("/org/freedesktop/DBus").unwrap(), interface: None, member: Member::new(member).unwrap() };
        message(kind, 0, serial, Some("org.freedesktop.DBus"), body)
    }

    fn text(value: &str) -> Value {
        Value::Atom(Atom::String(value.to_owned()))
    }

    fn decoded(mut bytes: &[u8]) -> Vec<Message> {
        let mut found = Vec::new();
        while !bytes.is_empty() {
            let (head, rest) = bytes.split_at(message::length(bytes).unwrap().unwrap());
            found.push(message::decode(head).unwrap().unwrap());
            bytes = rest;
        }
        found
    }

    fn write(bus: &mut Bus, peer: Peer, message: &Message) {
        bus.receive(peer, &message.encode(Endian::Little).unwrap()).unwrap().unwrap();
    }

    /// 認証と `Hello` を済ませた接続。
    fn joined(bus: &mut Bus) -> Peer {
        let peer = bus.connect();
        bus.receive(peer, b"\0AUTH EXTERNAL 31303030\r\nBEGIN\r\n").unwrap().unwrap();
        bus.take(peer);
        write(bus, peer, &driver("Hello", 1, Vec::new()));
        peer
    }

    /// サービスの持ち方。
    #[derive(Clone, Copy)]
    enum Way {
        Bytes,
        Local,
    }

    #[derive(Clone, Debug)]
    enum Op {
        /// 相手がサービスを呼ぶ。
        Ask { flags: u8 },
        /// サービスが相手に返事をする。
        Reply { to: u32 },
        /// サービスが相手を呼ぶ。
        Invoke { flags: u8 },
        /// サービスがシグナルを出す。
        Announce,
        /// 相手が切れる。
        Leave,
    }

    fn operation() -> impl Strategy<Value = Op> {
        let flags = prop_oneof![Just(0), Just(NO_REPLY_EXPECTED), Just(NO_AUTO_START)];
        prop_oneof![
            flags.clone().prop_map(|flags| Op::Ask { flags }),
            (1u32..20).prop_map(|to| Op::Reply { to }),
            flags.prop_map(|flags| Op::Invoke { flags }),
            Just(Op::Announce),
            Just(Op::Leave),
        ]
    }

    struct Run {
        bus: Bus,
        way: Way,
        service: Peer,
        client: Peer,
        /// サービスと相手に届いた伝文。
        service_saw: Vec<Message>,
        client_saw: Vec<Message>,
    }

    impl Run {
        fn new(way: Way) -> Run {
            let mut bus = Bus::new(USER, 1);
            let client = joined(&mut bus);
            write(&mut bus, client, &driver("AddMatch", 2, vec![text("type='signal'")]));
            let name = BusName::new(SERVICE).unwrap();
            let service = match way {
                Way::Local => bus.local(&name),
                Way::Bytes => {
                    let peer = joined(&mut bus);
                    write(&mut bus, peer, &driver("RequestName", 2, vec![text(SERVICE), Value::Atom(Atom::Uint32(0))]));
                    peer
                }
            };
            let mut run = Run { bus, way, service, client, service_saw: Vec::new(), client_saw: Vec::new() };
            run.collect();
            // 呼び出しの返事は、中のサービスには無い。
            run.service_saw.retain(|message| !matches!(message.kind, Kind::Return { .. }));
            run
        }

        fn collect(&mut self) {
            match self.way {
                Way::Local => {
                    while let Some(message) = self.bus.next(self.service) {
                        self.service_saw.push(message);
                    }
                }
                Way::Bytes => self.service_saw.extend(decoded(&self.bus.take(self.service))),
            }
            self.client_saw.extend(decoded(&self.bus.take(self.client)));
        }

        fn serve(&mut self, message: Message) {
            match self.way {
                Way::Local => self.bus.send(self.service, message).unwrap().unwrap(),
                Way::Bytes => write(&mut self.bus, self.service, &message),
            }
        }

        fn apply(&mut self, op: &Op, serial: u32, present: bool) {
            let client = ":1.0";
            match op {
                Op::Ask { flags } if present => write(&mut self.bus, self.client, &call("org.example.I", "Ask", *flags, serial, SERVICE, Vec::new())),
                Op::Reply { to } => self.serve(message(Kind::Return { reply_to: *to }, 0, serial, Some(client), Vec::new())),
                Op::Invoke { flags } => self.serve(call("org.example.I", "Invoke", *flags, serial, client, vec![text("x")])),
                Op::Announce => {
                    let kind = Kind::Signal { path: path(), interface: Interface::new("org.example.I").unwrap(), member: Member::new("Done").unwrap() };
                    self.serve(message(kind, 0, serial, None, Vec::new()));
                }
                Op::Leave if present => self.bus.disconnect(self.client),
                Op::Ask { .. } | Op::Leave => {}
            }
            self.collect();
        }
    }

    /// バスの返事の番号は、呼び出しの数で決まるので比べない。
    fn unnumbered(messages: &[Message]) -> Vec<(Kind, Option<BusName>, Option<BusName>, Vec<Value>)> {
        messages.iter().map(|message| (message.kind.clone(), message.sender.clone(), message.destination.clone(), message.body.clone())).collect()
    }

    proptest! {
        #[test]
        fn a_local_service_sees_what_a_connected_one_sees(ops in proptest::collection::vec(operation(), 0..24)) {
            let mut bytes = Run::new(Way::Bytes);
            let mut local = Run::new(Way::Local);
            let mut present = true;
            for (serial, op) in (10u32..).zip(&ops) {
                bytes.apply(op, serial, present);
                local.apply(op, serial, present);
                present &= !matches!(op, Op::Leave);
            }
            prop_assert_eq!(unnumbered(&local.client_saw), unnumbered(&bytes.client_saw));
            prop_assert_eq!(unnumbered(&local.service_saw), unnumbered(&bytes.service_saw));
        }
    }
}
