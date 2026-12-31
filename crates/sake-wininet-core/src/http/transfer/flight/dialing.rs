//! つなぐまで (名前を引く、番地を順に試す) と、閉じること。

use sake_net_core::inet::Endpoint;
use sake_net_core::inet::outbound::Secure;
use sake_net_core::winsock::resolve::Found;
use sake_net_core::winsock::stream::{Connected, Dial};
use sake_ordered::BTreeMap;

use super::super::fault::Fault;
use super::super::Line;
use super::{Flight, Stage};
use crate::http::status::Event;

/// `localhost` を引いた番地の並びの初めの IPv6 の番地の文字。
const LOOPBACK_SIX: &[u8] = b"[::1]";

/// 番地の文字。
pub(super) fn written_address(address: [u8; 4]) -> Vec<u8> {
    core::net::Ipv4Addr::from(address).to_string().into_bytes()
}

impl Flight {
    /// 相手の番地を決めて、つなぎ始める。
    ///
    /// # 契約
    /// - 後: よその名前は呼ぶ側が引くまで待つ。空の区切り (`a..b`) のある名前は 123、外との通信を引き受けていなければ 12007 @test(a_name_is_looked_up_and_its_addresses_are_tried)
    pub(in crate::http::transfer) fn depart(&mut self, line: &mut Line<'_>, known: &mut BTreeMap<Vec<u8>, ()>) {
        // 名前を引く知らせはプロセスで名前ごとに一度
        let first = known.insert(self.target.host.to_ascii_lowercase(), ()).is_none();
        self.announcing = first;
        if first {
            self.events.push(Event::Resolving(self.target.host.clone()));
        }
        if let Some(address) = self.target.literal() {
            if first {
                let text = if self.target.local() { LOOPBACK_SIX.to_vec() } else { written_address(address) };
                self.events.push(Event::Resolved(text));
            }
            self.addresses = vec![address];
            self.connect(line);
        } else if self.target.host.windows(2).any(|pair| pair == b"..") {
            self.stage = Stage::Failed(Fault::InvalidName);
        } else if line.net.networked() {
            self.stage = Stage::Resolving(line.net.look_up(self.target.host.clone()));
        } else {
            self.stage = Stage::Failed(Fault::NameNotResolved);
        }
    }

    pub(super) fn connect(&mut self, line: &mut Line<'_>) {
        let Some(&address) = self.addresses.first() else {
            self.stage = Stage::Failed(Fault::CannotConnect);
            return;
        };
        let owner = line.owner(self.socket);
        line.changed = true;
        let to = Endpoint { address, port: self.target.port };
        let dial = Dial { to, now: line.now };
        // localhost は先に ::1 を試す。通信の表に IPv6 の受け手は無いので、すぐ次の番地へ移る
        if self.target.local() {
            self.events.push(Event::Connecting(LOOPBACK_SIX.to_vec()));
        }
        self.events.push(Event::Connecting(written_address(address)));
        let connected = if self.target.secure {
            let Ok(name) = core::str::from_utf8(&self.target.host) else {
                self.stage = Stage::Failed(Fault::InvalidName);
                return;
            };
            line.net.connect_secure(owner, dial, Secure { name: name.to_owned(), ignored: self.target.ignored })
        } else {
            line.net.connect(owner, dial)
        };
        self.stage = match connected {
            Ok(Connected::Joined) => {
                self.events.push(Event::Connected(written_address(address)));
                Stage::Writing
            }
            Ok(Connected::Dialing) => Stage::Connecting(None),
            Ok(Connected::FailedAt { at, .. }) => Stage::Connecting(Some(at)),
            Err(_) => Stage::Failed(Fault::CannotConnect),
        };
    }

    /// 名前の答えを受ける。この機械に外への IPv6 は無いので、IPv4 の番地の無い名前は 12007。
    pub(super) fn resolved(&mut self, line: &mut Line<'_>, found: Found) {
        let Some(&address) = found.four.first() else {
            self.stage = Stage::Failed(Fault::NameNotResolved);
            return;
        };
        if self.announcing {
            self.events.push(Event::Resolved(written_address(address)));
        }
        self.addresses = found.four;
        self.connect(line);
    }

    /// 今の番地につながらなければ次の番地を試し、無ければ失敗にする。
    pub(super) fn unreachable(&mut self, line: &mut Line<'_>, made: &mut u32, fault: Fault) {
        if self.addresses.len() > 1 {
            self.addresses.remove(0);
            self.deadline = None;
            self.again(line, made);
        } else {
            self.fail(line, fault);
        }
    }

    /// 接続を閉じる。つながっていた接続だけ知らせる。
    pub(in crate::http::transfer) fn shut(&mut self, line: &mut Line<'_>) {
        if matches!(self.stage, Stage::Writing | Stage::Reading | Stage::Released) {
            self.events.push(Event::Closing);
            self.events.push(Event::Closed);
        }
        line.close(self.socket);
    }
}
