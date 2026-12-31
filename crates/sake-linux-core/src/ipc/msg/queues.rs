//! 全ての列と、待っている呼び出し。列に届いた伝文は、待っている受け手に直に渡す。

use sake_ordered::BTreeMap;

use super::{Last, Message, Queue, Selection};
use crate::errno::Errno;
use crate::ipc::{Credentials, Found, Get, Table, Want};

#[cfg(test)]
mod tests;

/// 呼んだスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sender {
    /// スレッドの番号。
    pub thread: u32,
    /// 実効の利用者とグループ。
    pub caller: Credentials,
    /// プロセスと今の時刻。
    pub now: Last,
}

/// `msgsnd` の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sending {
    /// 列の番号。
    pub queue: u32,
    /// 送る伝文。
    pub message: Message,
    /// 待たない。
    pub nowait: bool,
}

/// `msgrcv` の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receiving {
    /// 列の番号。
    pub queue: u32,
    /// 受け取る伝文。
    pub selection: Selection,
    /// 受け取れる長さ。
    pub room: usize,
    /// 長ければ切り詰める。
    pub truncate: bool,
    /// 待たない。
    pub nowait: bool,
}

/// 送った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// 送った。
    Done,
    /// 空きを待つ。
    Waits,
}

/// 待っている受け手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Receiver {
    queue: u32,
    thread: u32,
    process: u32,
    selection: Selection,
    room: usize,
    truncate: bool,
}

/// 空きを待っている送り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Waiting {
    queue: u32,
    thread: u32,
    length: usize,
}

/// 全ての列と、それを待つ呼び出し。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queues {
    pub(super) table: Table<Queue>,
    /// 伝文を待つ受け手 (待ち始めた順)。
    receivers: Vec<Receiver>,
    /// 空きを待つ送り手 (待ち始めた順)。
    senders: Vec<Waiting>,
    /// 待っていた呼び出しへの、続ける前に決まった答え。
    handed: BTreeMap<u32, Result<Message, Errno>>,
    /// 空きを待っている送り手の呼び出し。伝文は、待ち始める前に読んだもの。
    held: BTreeMap<u32, Sending>,
}

impl Queues {
    /// `msgget`。
    ///
    /// # 契約
    /// - 拒む: [`Table::find`] の通り
    /// - 後: 列の番号 @test(sake-linux-core ipc::msg::queues::tests::a_message_reaches_the_first_waiting_receiver)
    pub fn open(&mut self, get: Get, caller: Credentials, now: u64) -> Result<u32, Errno> {
        match self.table.find(get, caller)? {
            Found::Old(id) => Ok(id),
            Found::New => self.table.insert(get, caller, Queue::new(now)),
        }
    }

    /// `msgsnd`。
    ///
    /// # 契約
    /// - 拒む: 無い列なら EINVAL (待つ間に消えたら EIDRM)、書けなければ EACCES、一杯で待たないなら EAGAIN
    /// - 後: 待っている受け手に合えば直に渡し、他は列の末尾に足す。一杯か、先に待つ送り手が入れられる間は待つ @test(sake-linux-core ipc::msg::queues::tests::senders_go_in_the_order_they_waited)
    pub fn send(&mut self, sending: &Sending, by: Sender) -> Result<Sent, Errno> {
        if let Some(Err(errno)) = self.handed.remove(&by.thread) {
            self.held.remove(&by.thread);
            return Err(errno);
        }
        let id = sending.queue;
        let entry = self.table.get_mut(id)?;
        entry.permission.check(by.caller, Want::Write)?;
        let queue = &mut entry.object;
        let length = sending.message.text.len();
        let mut behind = false;
        let mut waiting = None;
        for (at, earlier) in self.senders.iter().enumerate() {
            if earlier.thread == by.thread {
                waiting = Some(at);
                break;
            }
            behind |= earlier.queue == id && queue.fits(earlier.length);
        }
        if !queue.fits(length) || waiting.is_some() && behind {
            if sending.nowait {
                return Err(Errno::Again);
            }
            if waiting.is_none() {
                self.senders.push(Waiting { queue: id, thread: by.thread, length });
                self.held.insert(by.thread, sending.clone());
            }
            return Ok(Sent::Waits);
        }
        if let Some(at) = waiting {
            self.senders.remove(at);
        }
        self.held.remove(&by.thread);
        queue.sent = by.now;
        let mut at = 0;
        while let Some(&receiver) = self.receivers.get(at) {
            if receiver.queue != id || !receiver.selection.takes(sending.message.kind) {
                at = at.saturating_add(1);
                continue;
            }
            self.receivers.remove(at);
            if length > receiver.room && !receiver.truncate {
                self.handed.insert(receiver.thread, Err(Errno::ArgumentsTooLong));
                continue;
            }
            let mut message = sending.message.clone();
            message.text.truncate(receiver.room);
            queue.received = Last { process: receiver.process, time: by.now.time };
            self.handed.insert(receiver.thread, Ok(message));
            return Ok(Sent::Done);
        }
        queue.send(sending.message.clone(), by.now);
        Ok(Sent::Done)
    }

    /// 待っていた `msgsnd` を続ける。
    ///
    /// # 契約
    /// - 拒む: 待っていない呼び出しは EINVAL、他は [`Queues::send`] の通り
    /// - 後: 待ち始める前に読んだ伝文を送る @test(sake-linux-core ipc::msg::queues::tests::senders_go_in_the_order_they_waited)
    pub fn resend(&mut self, by: Sender) -> Result<Sent, Errno> {
        let sending = self.held.get(&by.thread).cloned().ok_or(Errno::Invalid)?;
        let sent = self.send(&sending, by);
        if sent != Ok(Sent::Waits) {
            self.held.remove(&by.thread);
        }
        sent
    }

    /// `msgrcv`。`None` は伝文を待つ。
    ///
    /// # 契約
    /// - 拒む: 無い列なら EINVAL (待つ間に消えたら EIDRM)、読めなければ EACCES、無くて待たないなら ENOMSG、長すぎて切り詰めないなら E2BIG
    /// - 後: 渡された伝文か、選ぶ伝文 @test(sake-linux-core ipc::msg::queues::tests::a_message_reaches_the_first_waiting_receiver)
    pub fn receive(&mut self, receiving: Receiving, by: Sender) -> Result<Option<Message>, Errno> {
        if let Some(answer) = self.handed.remove(&by.thread) {
            return answer.map(Some);
        }
        let Receiving { queue: id, selection, room, truncate, nowait } = receiving;
        let entry = self.table.get_mut(id)?;
        entry.permission.check(by.caller, Want::Read)?;
        let waiting = self.receivers.iter().position(|receiver| receiver.thread == by.thread);
        let answer = entry.object.receive(selection, room, truncate, by.now)?;
        if answer.is_none() {
            if nowait {
                return Err(Errno::NoMessage);
            }
            if waiting.is_none() {
                self.receivers.push(Receiver { queue: id, thread: by.thread, process: by.now.process, selection, room, truncate });
            }
        } else if let Some(at) = waiting {
            self.receivers.remove(at);
        }
        Ok(answer)
    }

    /// 列 `id` を消す。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM
    /// - 後: 待っていた呼び出しは EIDRM @test(sake-linux-core ipc::msg::queues::tests::senders_go_in_the_order_they_waited)
    pub fn remove(&mut self, id: u32, caller: Credentials) -> Result<(), Errno> {
        self.table.get(id)?.permission.governs(caller)?;
        self.table.remove(id)?;
        for receiver in &self.receivers {
            if receiver.queue == id {
                self.handed.insert(receiver.thread, Err(Errno::Removed));
            }
        }
        for sender in &self.senders {
            if sender.queue == id {
                self.handed.insert(sender.thread, Err(Errno::Removed));
            }
        }
        self.wake(id);
        Ok(())
    }

    /// 列 `id` を待っている呼び出しを待ちの列から外し、続けるときに確かめ直させる。
    pub(super) fn wake(&mut self, id: u32) {
        self.receivers.retain(|receiver| receiver.queue != id);
        self.senders.retain(|sender| sender.queue != id);
    }

    /// スレッド `thread` は、もう待たない (呼び出しが中断されたか、終わった)。
    ///
    /// # 契約
    /// - 後: 待ちの列にも、渡すものにも無い @test(sake-linux-core ipc::msg::queues::tests::a_message_reaches_the_first_waiting_receiver)
    pub fn forget(&mut self, thread: u32) {
        self.handed.remove(&thread);
        self.held.remove(&thread);
        self.receivers.retain(|receiver| receiver.thread != thread);
        self.senders.retain(|sender| sender.thread != thread);
    }
}
