//! アクセシビリティ (AT-SPI) のバス。セッションバスを兼ねる。アプリはこのバスにつないで、登録先 (`org.a11y.atspi.Registry`) に自分の根を知らせる。
//! バスは [`sake_dbus::bus`] で、登録先は同じプロセスの中のサービス。バイト列を受けてバイト列を返すだけで、
//! ソケットもゲストも知らない。
//!
//! 扱わない呼び出しは [`Stopped`] で止める。

mod registry;
mod scene;
mod tree;
mod walk;

use sake_dbus::bus::{Bus, Closed, Peer};
use sake_dbus::names::{BusName, ObjectPath};
use sake_scene::Id;

/// 扱わない使い方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// アプリが部品を操作できなかった。
    Refused(Id),
    /// バスの扱わない呼び出し。
    Bus(sake_dbus::bus::Stopped),
    /// 登録先の扱わない伝文。
    Registry(String),
}

impl From<sake_dbus::bus::Stopped> for Stopped {
    fn from(stopped: sake_dbus::bus::Stopped) -> Stopped {
        Stopped::Bus(stopped)
    }
}

/// 登録を済ませたアプリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    /// バスの上の名。
    pub name: BusName,
    /// 根の部品の道。
    pub root: ObjectPath,
}

/// アクセシビリティのバスと登録先。
#[derive(Debug)]
pub struct Accessibility {
    bus: Bus,
    registry: Peer,
    /// 登録先の送る伝文の番号。
    serial: u32,
    applications: Vec<Application>,
    /// アプリに付けた番号の数。
    numbered: i32,
    walk: walk::Walk,
    /// このバスの番地。
    address: String,
}

impl Accessibility {
    /// 利用者 `user` の接続を受ける、番号 `guid` のバス。`address` は、接続を受ける番地。
    pub fn new(user: u32, guid: u128, address: &str) -> Result<Accessibility, Stopped> {
        let mut bus = Bus::new(user, guid);
        let registry = bus.local(&registry::name()?);
        let mut found = Accessibility { bus, registry, serial: 0, applications: Vec::new(), numbered: 0, walk: walk::Walk::default(), address: address.to_owned() };
        found.watch()?;
        found.launch()?;
        found.serve()?;
        Ok(found)
    }

    /// 新しい接続。
    pub fn connect(&mut self) -> Peer {
        self.bus.connect()
    }

    /// 接続に送るバイトを取り出す。
    pub fn take(&mut self, peer: Peer) -> Vec<u8> {
        self.bus.take(peer)
    }

    /// 接続から届いたバイトを受ける。
    pub fn receive(&mut self, peer: Peer, bytes: &[u8]) -> Result<Result<(), Closed>, Stopped> {
        let received = self.bus.receive(peer, bytes)?;
        self.serve()?;
        Ok(received)
    }

    /// 接続を閉じる。
    pub fn disconnect(&mut self, peer: Peer) -> Result<(), Stopped> {
        self.bus.disconnect(peer);
        self.serve()
    }

    /// 登録しているアプリ (登録した順)。
    #[must_use]
    pub fn applications(&self) -> &[Application] {
        &self.applications
    }
}
