//! System V の伝文の列の呼び出し (`msgget`・`msgsnd`・`msgrcv`・`msgctl` と、i386 の `ipc`)。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mem::guest::{host_len, len64};
use sake_num::low_word;
use sake_linux_core::ipc::msg::{self, Command, Last, Message, Receiving, Selection, Sender, Sending, Sent, Way};
use sake_linux_core::ipc::{Caller, Get, Layout};
use sake_linux_core::userns::places::Asker;

use crate::abi::Abi;
use crate::calls::semaphores::{ControlSet, Timing};
use crate::calls::shared_memory::ControlSegment;
use crate::calls::{Service, time::since_1970};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 伝文の列の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageCall {
    /// msgget。
    Get,
    /// msgsnd。
    Send,
    /// msgrcv。
    Receive,
    /// msgctl。
    Control,
    /// i386 の `ipc` にまとめた呼び出し。
    Multiplexed,
}

/// `msgsnd` の引数。
#[derive(Clone, Copy)]
struct SendRequest {
    queue: u32,
    at: u64,
    size: u64,
    flags: u32,
}

/// `msgrcv` の引数。
#[derive(Clone, Copy)]
struct ReceiveRequest {
    queue: u32,
    at: u64,
    size: u64,
    kind: u64,
    flags: u32,
}

/// `msgctl` の引数。
#[derive(Clone, Copy)]
struct ControlRequest {
    queue: u32,
    command: u32,
    at: u64,
    way: Way,
}

/// `ipc` の `shmctl` の命令の版の印 (`IPC_64`)。
const VERSIONED: u32 = 0x100;

/// 待つ呼び出しの印。
const BLOCKED: Waits = Waits { case: Case::EndlessMessage, done: 0, until: None, input: false, opened: None, queued: 0, reading: None };

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 伝文の列の呼び出し `call` を行う。
    ///
    /// # 契約
    /// - 拒む: [`msg::Queues`] の通りと、触れられない番地なら EFAULT
    /// - 後: 列の番号、受け取った長さ、他は 0 か使っている一番後ろの場所 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory, self.queues — 受け取った伝文を書けなければ、伝文は失われる
    pub(in crate::calls) fn messages(&mut self, call: MessageCall, arguments: [u64; 6]) -> Result<u64, Failure> {
        let [first, second, third, fourth, fifth, _] = arguments;
        match call {
            MessageCall::Get => self.message_queue(low32(first), low32(second)),
            MessageCall::Send => self.message_send(SendRequest { queue: low32(first), at: second, size: self.signed(third), flags: low32(fourth) }),
            MessageCall::Receive => self.message_receive(ReceiveRequest { queue: low32(first), at: second, size: self.signed(third), kind: self.signed(fourth), flags: low32(fifth) }),
            MessageCall::Control => {
                let way = match self.abi {
                    Abi::I386 => Way::Direct,
                    Abi::Arm64 | Abi::X64 => Way::Wide,
                };
                self.message_control(ControlRequest { queue: low32(first), command: low32(second), at: third, way })
            }
            MessageCall::Multiplexed => self.multiplexed(arguments),
        }
    }

    /// i386 の `ipc`。命令の上の 16 ビットは、呼び方の版。
    fn multiplexed(&mut self, [call, first, second, third, at, fifth]: [u64; 6]) -> Result<u64, Failure> {
        let call = low32(call);
        match call & 0xFFFF {
            11 => self.message_send(SendRequest { queue: low32(first), at, size: self.signed(second), flags: low32(third) }),
            12 => {
                // (版 0 は、番地と型の組を指す番地を渡す)
                let (at, kind) = if call >> 16 == 0 {
                    let pair = self.read_all(at, 8)?;
                    let &[at, kind] = self.abi.decode(&pair).as_slice() else { return Err(Errno::BadAddress.into()) };
                    (at, kind)
                } else {
                    (at, fifth)
                };
                self.message_receive(ReceiveRequest { queue: low32(first), at, size: self.signed(second), kind: self.signed(kind), flags: low32(third) })
            }
            13 => self.message_queue(low32(first), low32(second)),
            14 => self.message_control(ControlRequest { queue: low32(first), command: low32(second), at, way: Way::Multiplexed }),
            1 => self.semaphore_operate(low32(first), at, low32(second), None),
            2 => self.semaphore_set(low32(first), low32(second), low32(third)),
            3 => {
                // (`semctl` の四つ目の引数は、番地の指す先にある)
                if at == 0 {
                    return Err(Errno::Invalid.into());
                }
                let word = self.abi.word();
                let bytes = self.read_all(at, word)?;
                let &[argument] = self.abi.decode(&bytes).as_slice() else { return Err(Errno::BadAddress.into()) };
                self.semaphore_control(ControlSet { set: low32(first), number: low32(second), command: low32(third), argument, way: Way::Multiplexed })
            }
            4 => self.semaphore_operate(low32(first), at, low32(second), Some((fifth, Timing::Long))),
            21 => {
                // (版 1 は iBCS の呼び方で、Linux は断る。番地は `first` の次の引数の指す先へ返す)
                if call >> 16 == 1 {
                    return Err(Errno::Invalid.into());
                }
                let address = self.segment_attach(low32(first), at, low32(second))?;
                self.write_all(third, &self.abi.encode(&[address]))?;
                Ok(0)
            }
            22 => self.segment_detach(at),
            23 => self.segment_open(low32(first), second, low32(third)),
            24 => {
                let command = low32(second);
                let (command, layout) = if command & VERSIONED != 0 { (command & !VERSIONED, Layout::Narrow) } else { (command, Layout::Old) };
                self.segment_control(ControlSegment { segment: low32(first), command, at, layout })
            }
            _ => Err(Errno::NoCall.into()),
        }
    }

    /// `long` の引数を符号を広げた値。
    fn signed(&self, value: u64) -> u64 {
        if self.abi.word() == 4 { i64::from(low32(value).cast_signed()).cast_unsigned() } else { value }
    }

    pub(in crate::calls) fn caller(&self) -> Caller {
        let identity = self.identity();
        let asker = Asker { process: self.process.number(), user: identity.user };
        let capable = self.disk.users.capable_in(asker, self.ipc.owner(self.number));
        Caller { user: identity.user, group: identity.group, capable }
    }

    fn sender(&mut self) -> Sender {
        let time = since_1970(self.host.wall()).seconds;
        Sender { thread: self.number, caller: self.caller(), now: Last { process: self.identity().process, time } }
    }

    fn message_queue(&mut self, key: u32, flags: u32) -> Result<u64, Failure> {
        let now = self.sender();
        Ok(self.ipc.of_mut(self.number).messages.open(Get { key, flags, most: msg::MOST_QUEUES }, now.caller, now.now.time)?.into())
    }

    fn message_send(&mut self, SendRequest { queue, at, size, flags }: SendRequest) -> Result<u64, Failure> {
        let by = self.sender();
        // (待っていた呼び出しは、始めに読んだ伝文を送る)
        let sent = if self.resumed.is_some() {
            self.ipc.of_mut(self.number).messages.resend(by)?
        } else {
            let word = self.abi.word();
            let kind = self.read_all(at, word)?;
            let &[kind] = self.abi.decode(&kind).as_slice() else { return Err(Errno::BadAddress.into()) };
            let kind = self.signed(kind).cast_signed();
            let text = self.read_all(at.wrapping_add(len64(word)), msg::sendable(queue, size, kind)?)?;
            self.ipc.of_mut(self.number).messages.send(&Sending { queue, message: Message { kind, text }, nowait: flags & msg::NOWAIT != 0 }, by)?
        };
        match sent {
            Sent::Done => Ok(0),
            Sent::Waits => Err(Failure::Waits(BLOCKED)),
        }
    }

    fn message_receive(&mut self, ReceiveRequest { queue, at, size, kind, flags }: ReceiveRequest) -> Result<u64, Failure> {
        if queue.cast_signed() < 0 || size.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let selection = Selection::requested(kind.cast_signed(), flags)?;
        let room = host_len(low_word(size.min(len64(msg::LARGEST))));
        let receiving = Receiving { queue, selection, room, truncate: flags & msg::TRUNCATE != 0, nowait: flags & msg::NOWAIT != 0 };
        let by = self.sender();
        let Some(message) = self.ipc.of_mut(self.number).messages.receive(receiving, by)? else { return Err(Failure::Waits(BLOCKED)) };
        let word = self.abi.word();
        let kind = self.abi.encode(&[message.kind.cast_unsigned()]);
        self.write_all(at, &kind)?;
        self.write_all(at.wrapping_add(len64(word)), &message.text)?;
        Ok(len64(message.text.len()))
    }

    fn message_control(&mut self, ControlRequest { queue, command, at, way }: ControlRequest) -> Result<u64, Failure> {
        if queue.cast_signed() < 0 || command.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let by = self.sender();
        let command = Command::requested(command, way)?;
        match command {
            Command::Remove => {
                self.ipc.of_mut(self.number).messages.remove(queue, by.caller)?;
                Ok(0)
            }
            Command::Set(layout) => {
                let record = self.read_all(at, msg::size(layout))?;
                let view = self.view();
                self.ipc.of_mut(self.number).messages.configure(queue, msg::settings(layout, &record)?, by.caller, view, by.now.time)?;
                Ok(0)
            }
            Command::Limits | Command::Usage => {
                let (highest, record) = self.ipc.of_mut(self.number).messages.limits(command == Command::Usage);
                self.write_all(at, &record)?;
                Ok(highest.into())
            }
            Command::Stat(_) | Command::ByPlace(_) | Command::AnyByPlace(_) => {
                let view = self.view();
                let (answer, record) = self.ipc.of_mut(self.number).messages.described(queue, command, by.caller, view, self.pids.view(self.number))?;
                self.write_all(at, &record)?;
                Ok(answer.into())
            }
        }
    }
}
