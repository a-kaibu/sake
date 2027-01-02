//! アクセシビリティのバス ([`sake_atspi`]) の口。GTK などのアプリは、環境変数 `AT_SPI_BUS_ADDRESS` の番地につなぐ。

use sake_atspi::Accessibility;
use sake_dbus::bus::Peer;
use sake_files::SocketName;
use sake_files::store::Store;
use sake_linux::disk::Disk;

use super::Ended;
use super::port::{Port, Protocol};

/// ゲストに知らせる番地。
pub(super) const ADDRESS: &std::ffi::CStr = c"AT_SPI_BUS_ADDRESS=unix:path=/tmp/at-spi/bus";
/// 同じバスがセッションバスを兼ねる。Qt はセッションバスに聞いてから、部品の木を出し始める。
pub(super) const SESSION: &std::ffi::CStr = c"DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/at-spi/bus";
/// GTK 2 は、この部品を読み込むアプリだけが部品の木を出す (デスクトップでは at-spi2-core の起動の設定が入れる)。
pub(super) const GTK2_MODULES: &std::ffi::CStr = c"GTK_MODULES=gail:atk-bridge";
/// GTK 3 は、XInput2 があって XKEYBOARD の無いサーバーでキーを受けると落ちる (本物の Xvfb でも XKEYBOARD を隠すと落ちる)。
/// 画面のサーバーは XKEYBOARD を持たないので、GTK 3 には中核の装置の出来事を使わせる。GTK 4 はこの変数を読まない。
pub(super) const GTK3_CORE_DEVICES: &std::ffi::CStr = c"GDK_CORE_DEVICE_EVENTS=1";
/// [`ADDRESS`] の値。
const BUS: &str = "unix:path=/tmp/at-spi/bus";
/// バスの番号。実行を同じにするために決めた値。
const GUID: u128 = 0x7361_6b65_2061_742d_7370_6920_6275_7321;

/// `disk` にアクセシビリティのバスの口を作る。利用者 `user` の接続を受ける。
pub(super) fn listen<S: Store>(disk: &mut Disk<S>, user: u32) -> Result<Port<Accessibility, Peer>, String> {
    let bus = Accessibility::new(user, GUID, BUS).map_err(|stopped| format!("アクセシビリティのバスを作れない: {stopped:?}"))?;
    Port::listen(disk, bus, b"/tmp/at-spi", &[SocketName::File(b"/tmp/at-spi/bus")]).map_err(|failure| format!("アクセシビリティのバスの口を作れない: {failure:?}"))
}

impl Protocol<Peer> for Accessibility {
    fn connect(&mut self) -> Option<Peer> {
        Some(Accessibility::connect(self))
    }

    fn receive(&mut self, client: Peer, bytes: &[u8]) -> Result<bool, Box<Ended>> {
        Accessibility::receive(self, client, bytes).map(|received| received.is_ok()).map_err(|stopped| Box::new(Ended::Accessibility(stopped)))
    }

    fn take(&mut self, client: Peer) -> Vec<u8> {
        Accessibility::take(self, client)
    }

    fn disconnect(&mut self, client: Peer) -> Result<(), Box<Ended>> {
        Accessibility::disconnect(self, client).map_err(|stopped| Box::new(Ended::Accessibility(stopped)))
    }
}
