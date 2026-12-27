//! 本物の dbus-daemon を起こして、つなぐ。

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use proptest::strategy::{Strategy, ValueTree as _};
use proptest::test_runner::{Config, TestRunner};
use sake_dbus::message::{self, Kind, Message};
use sake_dbus::names::{BusName, Interface, Member, ObjectPath};

/// 走っている dbus-daemon。捨てる時に止める。
pub(crate) struct Daemon {
    child: Child,
    pub(crate) path: String,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Daemon {
    pub(crate) fn start() -> Daemon {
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
pub(crate) struct Link {
    pub(crate) stream: UnixStream,
    pub(crate) name: BusName,
    pub(crate) serial: u32,
}

pub(crate) fn bus_call(member: &str, serial: u32) -> Message {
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
    /// 認証まで済ませた接続。名前はまだ無いので、バスの名を置く。
    pub(crate) fn authenticated(daemon: &Daemon) -> Link {
        let mut stream = UnixStream::connect(&daemon.path).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        // EXTERNAL の身元は、ソケットの持ち主に任せる (空の応答)。
        stream.write_all(b"\0AUTH EXTERNAL\r\n").unwrap();
        assert_eq!(line(&mut stream), "DATA");
        stream.write_all(b"DATA\r\n").unwrap();
        assert!(line(&mut stream).starts_with("OK "));
        stream.write_all(b"BEGIN\r\n").unwrap();
        Link { stream, name: BusName::new("org.freedesktop.DBus").unwrap(), serial: 1 }
    }

    /// 次の伝文。閉じられていれば `None`。
    pub(crate) fn receive(&mut self) -> Option<Message> {
        let mut bytes = vec![0; 16];
        self.stream.read_exact(&mut bytes).ok()?;
        let length = message::length(&bytes).unwrap().unwrap();
        bytes.resize(length, 0);
        self.stream.read_exact(&mut bytes[16..]).ok()?;
        Some(message::decode(&bytes).unwrap_or_else(|invalid| panic!("{invalid:?}: {bytes:?}")).unwrap())
    }

    pub(crate) fn next_serial(&mut self) -> u32 {
        self.serial = self.serial.checked_add(1).unwrap();
        self.serial
    }
}

pub(crate) fn line(stream: &mut UnixStream) -> String {
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        bytes.push(byte[0]);
    }
    String::from_utf8(bytes).unwrap().trim_end().to_owned()
}

/// いつも同じ値を作る生成器。
pub(crate) fn deterministic() -> TestRunner {
    TestRunner::new_with_rng(Config::default(), proptest::test_runner::TestRng::deterministic_rng(Config::default().rng_algorithm))
}

pub(crate) fn sample<T>(runner: &mut TestRunner, strategy: &impl Strategy<Value = T>) -> T {
    strategy.new_tree(runner).unwrap().current()
}

