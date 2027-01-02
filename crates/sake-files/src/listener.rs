//! seccomp の通知の記述子。知らせの列は OS の層が持ち、ここは待たずにできることだけを受ける。

use sake_net_core::local::Ready;

use crate::interest::Side;
use crate::store::Store;
use crate::table::{Status, Table, Target};
use crate::{Answer, Failure, Files, Refusal};

/// 通知の記述子の、待たずにできること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listening {
    /// 受け取られていない知らせがある。
    pub read: bool,
    /// 答えを待つ知らせがある。
    pub write: bool,
    /// 濾過を持つスレッドが居ない (`EPOLLHUP`)。
    pub hung: bool,
}

/// 何もできない。
const IDLE: Ready = Ready { read: false, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false };

impl<S: Store> Files<S> {
    /// 番号 `id` の通知の記述子を、空いている記述子に開く。exec で閉じる。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 何もできない記述子 @test(a_listener_shows_what_it_was_told)
    pub fn listener_open(&mut self, id: u64) -> Answer<i32> {
        let fd = self.table.lowest(0)?;
        self.table.open(fd, Target::Listener(id), crate::Opened { access: crate::Access::ReadWrite, status: Status::default(), written: false, kept: 0 }, true)?;
        self.table.listening.insert(id, IDLE);
        Ok(fd)
    }

    /// 記述子の通知の記述子の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、通知の記述子でなければ `Refusal::BadDescriptor`
    /// - 後: 開いたときの番号 @test(a_listener_shows_what_it_was_told)
    pub fn listener_of(&self, fd: i32) -> Answer<u64> {
        let Target::Listener(id) = self.table.description(fd)?.target else { return Err(Refusal::BadDescriptor.into()) };
        Ok(id)
    }

    /// 番号 `id` の記述子がまだ開いているか。
    ///
    /// # 契約
    /// - 後: 最後の記述子を閉じるまで真 @test(a_listener_shows_what_it_was_told)
    #[must_use]
    pub fn listener_alive(&self, id: u64) -> bool {
        self.table.listening.contains_key(&id)
    }

    /// 番号 `id` の記述子の、読める・書ける・濾過を持つスレッドが居ない (`EPOLLHUP`)。見張る epoll を起こす。
    ///
    /// # 契約
    /// - 後: 閉じていれば何もしない @test(a_listener_shows_what_it_was_told)
    pub fn listener_ready(&mut self, id: u64, Listening { read, write, hung }: Listening) {
        let ready = Ready { read, write, ended: hung, ..IDLE };
        let changed = match self.table.listening.get_mut(&id) {
            Some(held) if *held != ready => {
                *held = ready;
                true
            }
            Some(_) | None => false,
        };
        if changed {
            let events = u32::from(read) | if write { 0x4 } else { 0 } | if hung { 0x10 } else { 0 };
            self.table.wake(id, Side::Both, events);
        }
    }
}

impl Table {
    /// 最後の記述子の閉じた通知の記述子 `id` を忘れる。
    pub(crate) fn unlisten(&mut self, id: u64) {
        self.listening.remove(&id);
    }

    /// 通知の記述子 `id` の、待たずにできること。
    pub(crate) fn listening_ready(&self, id: u64) -> Answer<Ready> {
        self.listening.get(&id).copied().ok_or(Failure::Broken("通知の記述子が無い"))
    }
}

#[cfg(test)]
mod tests;
