//! sake の X サーバー ([`sake_x11`]) の口。

use sake_files::store::Store;
use sake_files::{Failure, SocketName};
use sake_geom::Size;
use sake_linux::disk::Disk;
use sake_x11::{Client, Server};

use super::Ended;
use super::port::{Port, Protocol};

/// X の画面の大きさ。
const SIZE: Size<u16> = Size { width: 1024, height: 768 };
/// X サーバーの待ち受ける名前。
const SOCKET: &[u8] = b"/tmp/.X11-unix/X0";

/// `disk` に X サーバーの口を作る。
pub(super) fn listen<S: Store>(disk: &mut Disk<S>) -> Result<Port<Server>, Failure> {
    Port::listen(disk, Server::new(SIZE), b"/tmp/.X11-unix", &[SocketName::Abstract(SOCKET), SocketName::File(SOCKET)])
}

impl Protocol for Server {
    type Client = Client;

    fn connect(&mut self) -> Option<Client> {
        Server::connect(self)
    }

    fn receive(&mut self, client: Client, bytes: &[u8]) -> Result<bool, Box<Ended>> {
        match Server::receive(self, client, bytes) {
            Ok(Ok(())) => Ok(true),
            Ok(Err(what)) => Err(Box::new(Ended::Display(what))),
            Err(sake_x11::Gone) => Ok(false),
        }
    }

    fn take(&mut self, client: Client) -> Vec<u8> {
        Server::take(self, client)
    }

    fn disconnect(&mut self, client: Client) -> Result<(), Box<Ended>> {
        Server::disconnect(self, client).map_err(|what| Box::new(Ended::Display(what)))
    }
}
