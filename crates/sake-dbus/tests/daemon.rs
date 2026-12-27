//! 本物の dbus-daemon との比較。こちらで書いた伝文を自分宛てに届けさせて読み、壊した伝文を断るかどうかも比べる。
//!
//! dbus-daemon が要る (Debian・Ubuntu の dbus)。

#![cfg(target_os = "linux")]

#[cfg(test)]
mod compared {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    use proptest::prelude::*;
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::{Config, TestRunner};
    use sake_dbus::Endian;
    use sake_dbus::message::{self, Kind, Message};
    use sake_dbus::names::{BusName, Interface, Member, ObjectPath};
    use sake_dbus::signature::{Basic, Type};
    use sake_dbus::value::{Array, Atom, Value};

    /// 走っている dbus-daemon。捨てる時に止める。
    struct Daemon {
        child: Child,
        path: String,
    }

    impl Drop for Daemon {
        fn drop(&mut self) {
            self.child.kill().unwrap();
            self.child.wait().unwrap();
        }
    }

    impl Daemon {
        fn start() -> Daemon {
            let mut child = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            let mut address = String::new();
            BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
            let path = address.trim_end().strip_prefix("unix:path=").map(|rest| rest.split(',').next().unwrap().to_owned());
            // 抽象名前空間の番地なら、道のある番地で起こし直す。
            let Some(path) = path else {
                child.kill().unwrap();
                child.wait().unwrap();
                return Daemon::listening();
            };
            Daemon { child, path }
        }

        fn listening() -> Daemon {
            let path = std::env::temp_dir().join(format!("sake-dbus-{}-{:?}", std::process::id(), std::thread::current().id())).display().to_string();
            let path: String = path.chars().filter(|letter| !"()".contains(*letter)).collect();
            let mut child = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .arg(format!("--address=unix:path={path}"))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let mut address = String::new();
            BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
            Daemon { child, path }
        }
    }

    /// 認証を済ませ、名前をもらった接続。
    struct Link {
        stream: UnixStream,
        name: BusName,
        serial: u32,
    }

    fn bus_call(member: &str, serial: u32) -> Message {
        Message {
            kind: Kind::Call { path: ObjectPath::new("/org/freedesktop/DBus").unwrap(), interface: Some(Interface::new("org.freedesktop.DBus").unwrap()), member: Member::new(member).unwrap() },
            flags: 0,
            serial,
            destination: Some(BusName::new("org.freedesktop.DBus").unwrap()),
            sender: None,
            body: Vec::new(),
        }
    }

    impl Link {
        fn open(daemon: &Daemon) -> Link {
            let mut stream = UnixStream::connect(&daemon.path).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            // EXTERNAL の身元は、ソケットの持ち主に任せる (空の応答)。
            stream.write_all(b"\0AUTH EXTERNAL\r\n").unwrap();
            assert_eq!(line(&mut stream), "DATA");
            stream.write_all(b"DATA\r\n").unwrap();
            assert!(line(&mut stream).starts_with("OK "));
            stream.write_all(b"BEGIN\r\n").unwrap();
            let mut link = Link { stream, name: BusName::new("org.freedesktop.DBus").unwrap(), serial: 1 };
            link.stream.write_all(&bus_call("Hello", 1).encode(Endian::Little).unwrap()).unwrap();
            let hello = link.receive().unwrap();
            let [Value::Atom(Atom::String(name))] = hello.body.as_slice() else { panic!("Hello の返事: {hello:?}") };
            link.name = BusName::new(name).unwrap();
            link
        }

        /// 次の伝文。閉じられていれば `None`。
        fn receive(&mut self) -> Option<Message> {
            let mut bytes = vec![0; 16];
            self.stream.read_exact(&mut bytes).ok()?;
            let length = message::length(&bytes).unwrap().unwrap();
            bytes.resize(length, 0);
            self.stream.read_exact(&mut bytes[16..]).ok()?;
            Some(message::decode(&bytes).unwrap_or_else(|invalid| panic!("{invalid:?}: {bytes:?}")).unwrap())
        }

        fn next_serial(&mut self) -> u32 {
            self.serial = self.serial.checked_add(1).unwrap();
            self.serial
        }

        /// `bytes` を送った後で、バスへの呼び出しの返事まで読む。閉じられたら `false`。
        fn accepted(&mut self, bytes: &[u8]) -> bool {
            let serial = self.next_serial();
            let mut all = bytes.to_vec();
            all.extend(bus_call("GetId", serial).encode(Endian::Little).unwrap());
            if self.stream.write_all(&all).is_err() {
                return false;
            }
            loop {
                match self.receive() {
                    None => return false,
                    Some(Message { kind: Kind::Return { reply_to }, .. }) if reply_to == serial => return true,
                    Some(_) => {}
                }
            }
        }
    }

    fn line(stream: &mut UnixStream) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            bytes.push(byte[0]);
        }
        String::from_utf8(bytes).unwrap().trim_end().to_owned()
    }

    fn basic() -> impl Strategy<Value = Basic> {
        // 記述子は、受け渡しを取り決めない接続では送れない。
        prop_oneof![
            Just(Basic::Byte),
            Just(Basic::Boolean),
            Just(Basic::Int16),
            Just(Basic::Uint16),
            Just(Basic::Int32),
            Just(Basic::Uint32),
            Just(Basic::Int64),
            Just(Basic::Uint64),
            Just(Basic::Double),
            Just(Basic::String),
            Just(Basic::ObjectPath),
            Just(Basic::Signature),
        ]
    }

    fn kind() -> impl Strategy<Value = Type> {
        let leaf = prop_oneof![4 => basic().prop_map(Type::Basic), 1 => Just(Type::Variant)];
        leaf.prop_recursive(3, 12, 3, |inner| {
            prop_oneof![
                inner.clone().prop_map(|element| Type::Array(Box::new(element))),
                proptest::collection::vec(inner.clone(), 1..4).prop_map(Type::Struct),
                (basic(), inner).prop_map(|(key, value)| Type::Array(Box::new(Type::Entry(key, Box::new(value))))),
            ]
        })
    }

    fn atom(basic: Basic) -> BoxedStrategy<Atom> {
        match basic {
            Basic::Byte => any::<u8>().prop_map(Atom::Byte).boxed(),
            Basic::Boolean => any::<bool>().prop_map(Atom::Boolean).boxed(),
            Basic::Int16 => any::<i16>().prop_map(Atom::Int16).boxed(),
            Basic::Uint16 => any::<u16>().prop_map(Atom::Uint16).boxed(),
            Basic::Int32 => any::<i32>().prop_map(Atom::Int32).boxed(),
            Basic::Uint32 => any::<u32>().prop_map(Atom::Uint32).boxed(),
            Basic::Int64 => any::<i64>().prop_map(Atom::Int64).boxed(),
            Basic::Uint64 => any::<u64>().prop_map(Atom::Uint64).boxed(),
            Basic::Double => any::<u64>().prop_map(Atom::Double).boxed(),
            Basic::String => "[^\u{0}]{0,12}".prop_map(Atom::String).boxed(),
            Basic::ObjectPath => "(/[A-Za-z0-9_]{1,4}){1,3}".prop_map(|path| Atom::ObjectPath(ObjectPath::new(&path).unwrap())).boxed(),
            Basic::Signature => proptest::collection::vec(prop_oneof![Just(Type::Variant), Just(Type::Basic(Basic::Uint32))], 0..4).prop_map(Atom::Signature).boxed(),
            Basic::UnixFd => any::<u32>().prop_map(Atom::UnixFd).boxed(),
        }
    }

    fn value(kind: Type) -> BoxedStrategy<Value> {
        match kind {
            Type::Basic(basic) => atom(basic).prop_map(Value::Atom).boxed(),
            Type::Variant => basic().prop_flat_map(atom).prop_map(|atom| Value::Variant(Box::new(Value::Atom(atom)))).boxed(),
            Type::Array(element) => {
                let element = *element;
                proptest::collection::vec(value(element.clone()), 0..3).prop_map(move |values| Value::Array(Array::new(element.clone(), values).unwrap())).boxed()
            }
            Type::Struct(fields) => fields.into_iter().map(value).collect::<Vec<_>>().prop_map(Value::Struct).boxed(),
            Type::Entry(key, inner) => (atom(key), value(*inner)).prop_map(|(key, value)| Value::Entry(key, Box::new(value))).boxed(),
        }
    }

    fn body() -> impl Strategy<Value = Vec<Value>> {
        proptest::collection::vec(kind().prop_flat_map(value), 0..4)
    }

    /// `which` 番目の種類の、`destination` 宛ての伝文。
    fn made(which: u32, body: Vec<Value>, destination: &BusName, serial: u32) -> Message {
        let (path, interface, member) = (ObjectPath::new("/a/b_1").unwrap(), Interface::new("a.b_2.c").unwrap(), Member::new("C_d3").unwrap());
        let kind = match which % 4 {
            0 => Kind::Signal { path, interface, member },
            1 => Kind::Call { path, interface: Some(interface), member },
            2 => Kind::Call { path, interface: None, member },
            _ => Kind::Error { name: interface, reply_to: 7 },
        };
        Message {
            kind,
            flags: 0,
            serial,
            destination: Some(destination.clone()),
            sender: None,
            body,
        }
    }

    /// いつも同じ値を作る生成器。
    fn deterministic() -> TestRunner {
        TestRunner::new_with_rng(Config::default(), proptest::test_runner::TestRng::deterministic_rng(Config::default().rng_algorithm))
    }

    fn sample<T>(runner: &mut TestRunner, strategy: &impl Strategy<Value = T>) -> T {
        strategy.new_tree(runner).unwrap().current()
    }

    #[test]
    fn the_daemon_delivers_what_is_written() {
        let daemon = Daemon::start();
        let mut link = Link::open(&daemon);
        let mut runner = deterministic();
        let strategy = body();
        for round in 0..600_u32 {
            let endian = if round % 2 == 0 { Endian::Little } else { Endian::Big };
            let serial = link.next_serial();
            // 返事は、呼び出しが無ければバスが届けない。
            let mut sent = made(round % 3, sample(&mut runner, &strategy), &link.name, serial);
            link.stream.write_all(&sent.encode(endian).unwrap()).unwrap();
            let mut got = loop {
                let got = link.receive().unwrap_or_else(|| panic!("断られた: {sent:?}"));
                if got.serial == serial && got.sender.as_ref() == Some(&link.name) {
                    break got;
                }
            };
            sent.sender = got.sender.take();
            got.sender = sent.sender.clone();
            assert_eq!(got, sent);
        }
    }

    #[test]
    fn a_damaged_message_is_refused_as_the_daemon_refuses_it() {
        let daemon = Daemon::start();
        let mut link = Link::open(&daemon);
        let mut runner = deterministic();
        let strategy = (body(), any::<proptest::sample::Index>(), any::<u8>(), any::<u32>());
        let mut compared = 0_u32;
        while compared < 1500 {
            let (body, place, byte, which) = sample(&mut runner, &strategy);
            let serial = link.next_serial();
            let endian = if which % 8 < 4 { Endian::Little } else { Endian::Big };
            let mut bytes = made(which, body, &link.name, serial).encode(endian).unwrap();
            let at = place.index(bytes.len());
            bytes[at] = byte;
            // 長さの欄が壊れると、相手は続きを待つので比べられない。
            if message::length(&bytes) != Ok(Some(bytes.len())) {
                continue;
            }
            let ours = message::decode(&bytes);
            // シグナルでない宛先の無い伝文は、バスが自分への呼び出しとして扱って接続を切る (読み方の規則ではない)。
            if matches!(&ours, Ok(Some(Message { destination: None, kind: Kind::Call { .. } | Kind::Return { .. } | Kind::Error { .. }, .. }))) {
                continue;
            }
            compared = compared.wrapping_add(1);
            let theirs = link.accepted(&bytes);
            assert_eq!(ours.is_ok(), theirs, "{at} 番目を {byte} に: {ours:?} {bytes:?}");
            if !theirs {
                link = Link::open(&daemon);
            }
        }
    }
}
