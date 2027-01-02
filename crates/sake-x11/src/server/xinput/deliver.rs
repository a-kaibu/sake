//! 入力の装置 (XTEST) の出来事の配送。装置の出来事は XInput2 の選びだけを見て、中核の装置の前に届ける。

use super::events::{self, CHANGED, Record};
use crate::server::input::Reached;
use crate::server::{Client, ROOT, Server};

/// 中核の装置に前に入力を出した装置 (まだ無ければ、次の入力で `DeviceChanged` を送る)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct Switched {
    pointer: bool,
    keyboard: bool,
}

impl Server {
    /// `reached` の接続に、ボタン・キー・動きの出来事を送る。
    pub(in crate::server) fn xi_deliver(&mut self, reached: &Reached, record: Record) {
        for &client in &reached.clients {
            self.xi_device(client, Record { event: reached.event, child: reached.child, ..record });
        }
    }

    /// 中核の装置に初めて入力が来たので、`DeviceChanged` を選んだ接続に知らせる (Xorg の `XISendDeviceChangedEvent`)。
    pub(in crate::server) fn xi_switch(&mut self, master: u16) {
        let seen = if master == events::POINTER { &mut self.switched.pointer } else { &mut self.switched.keyboard };
        if core::mem::replace(seen, true) {
            return;
        }
        let mut selecting: Vec<Client> = Vec::new();
        let mut rest = vec![ROOT];
        while let Some(id) = rest.pop() {
            selecting.extend(self.xi_listeners(id, master, CHANGED));
            if let Some(found) = self.windows.get(id) {
                rest.extend(found.children.iter().copied());
            }
        }
        for client in selecting {
            self.xi_changed(client, master);
        }
    }
}
