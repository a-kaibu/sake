//! パイプの関数の性質: 偽のハンドル・メモリ・外の世界で、端の引き方、待ち方と答え、非同期の要求。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Handle;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};
use sake_winapi::wait::Woken;
use sake_winapi::word::Word;

use sake_winapi::step::{Answer, Operation};

use super::ops::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use super::transfer::{Transfer, flush, transfer};
use super::*;
use crate::handles::Object;
use crate::notice::Area;
use crate::notice::tests::Fake as Sheets;
use crate::pipe::flow::Reach;
use crate::pipe::flow::tests::Fake as Flow;
use crate::pipe::link::Mode;
use crate::pipe::table::Pipes;
use crate::pipe::table::types::{Asked, LinkKey, Quiet};
use crate::ports::{Packet, PortKey};

/// 偽の呼び出しの文脈。
pub(crate) struct Desk {
    pub(crate) flow: Flow,
    sheet: Sheets,
    pub(crate) handles: BTreeMap<u32, Object>,
    thread: u32,
    /// 名前を開く関数の読むメモリ。
    pub(crate) text: crate::testing::Bytes,
}

const SERVER: u32 = 4;
const CLIENT: u32 = 8;
const NUL: u32 = 12;

impl Desk {
    pub(crate) fn new(width: Word) -> (Self, EndKey, EndKey, LinkKey) {
        let mut flow = Flow::new();
        let (key, server, client) = flow.joined();
        let handles = [(SERVER, Object::Pipe(server)), (CLIENT, Object::Pipe(client)), (NUL, Object::Null)].into_iter().collect();
        (Self { flow, sheet: Sheets::new(width), handles, thread: 1, text: crate::testing::Bytes::default() }, server, client, key)
    }
}

impl Sheet for Desk {
    fn width(&self) -> Word {
        self.sheet.width()
    }

    fn object(&self, handle: u32) -> Option<Object> {
        self.handles.get(&handle).copied()
    }

    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        Sheet::read(&mut self.sheet, at, into)
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Sheet::write(&mut self.sheet, at, bytes)
    }

    fn signal(&mut self, object: ObjectId, value: u64) -> Result<(), Halt> {
        Sheet::signal(&mut self.sheet, object, value)
    }

    fn retain(&mut self, object: ObjectId) -> Result<(), Halt> {
        Sheet::retain(&mut self.sheet, object)
    }

    fn release(&mut self, object: ObjectId) -> Result<(), Halt> {
        Sheet::release(&mut self.sheet, object)
    }
}

impl Reach for Desk {
    fn alive(&mut self, process: ProcessId) -> bool {
        self.flow.alive(process)
    }

    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt> {
        Reach::signal(&mut self.flow, process, object, value)
    }

    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt> {
        Reach::release(&mut self.flow, process, object)
    }

    fn write(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Reach::write(&mut self.flow, process, at, bytes)
    }
}

impl World<u8> for Desk {
    fn pipes(&mut self) -> &mut Pipes<u8> {
        &mut self.flow.pipes
    }

    fn post(&mut self, process: ProcessId, port: PortKey, packet: Packet) -> Result<(), Halt> {
        self.flow.post(process, port, packet)
    }
}

impl Answering for Desk {
    fn told(&self, end: EndKey, mode: Mode, asked: Asked) -> Result<[(u32, u32); 4], Broken> {
        self.flow.pipes.told(end, mode, asked)
    }
}

impl Calls<u8> for Desk {
    fn caller(&self) -> (ThreadId, ProcessId) {
        (ThreadId::saved(self.thread, NonZeroU32::MIN, InstanceId::new(1)), self.flow.me)
    }

    fn wake_signal(&mut self) -> Result<ObjectId, Halt> {
        Ok(self.sheet.event)
    }

    fn writable(&mut self, at: Va, len: usize) -> Result<(), Halt> {
        let mut scratch = vec![0; len.min(0x100)];
        Sheet::read(&mut self.sheet, at, &mut scratch)
    }

    fn bytes(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
        let mut bytes = vec![0; len];
        Sheet::read(&mut self.sheet, at, &mut bytes)?;
        Ok(bytes)
    }
}

fn read_of(end: EndKey, area: Option<Area>) -> Transfer {
    Transfer { end, reading: true, buffer: Va::new(0x1200), len: 8, count: Va::new(0x1100), area }
}

fn write_of(end: EndKey, len: u32) -> Transfer {
    Transfer { end, reading: false, buffer: Va::new(0x1400), len, count: Va::new(0x1104), area: None }
}

/// 待たない番号の問い合わせ `O` の答え。
fn opener<O: Operation<Args = (Handle, Va), Ask = Wait, Next = Waiting>>(state: O::State<'_>, args: (Handle, Va)) -> Result<Answer, Halt> {
    match O::start(state, args)? {
        Step::Done(answer) => Ok(answer),
        Step::Ask(..) => Err(Halt::Broken(Broken::State("番号の問い合わせが待った"))),
    }
}

fn width() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    /// ハンドルはパイプの端か、その誤りになる。
    #[test]
    fn a_handle_names_a_pipe_end_or_an_error(handle in prop_oneof![Just(SERVER), Just(CLIENT), Just(NUL), Just(16u32)]) {
        let (desk, server, client, _) = Desk::new(Word::Narrow);
        let found = end_of(&desk, handle, WinError::INVALID_FUNCTION).unwrap();
        let expected = match handle {
            SERVER => Ok(server),
            CLIENT => Ok(client),
            NUL => Err(WinError::INVALID_FUNCTION),
            _ => Err(WinError::INVALID_HANDLE),
        };
        prop_assert_eq!(found, expected);
    }

    /// 読むものが無ければ待ち、書かれれば起きて読んだものと数を受け取る。
    #[test]
    fn a_blocked_read_is_resumed_with_its_answer(data in prop::collection::vec(any::<u8>(), 1..4), width in width()) {
        let (mut desk, server, client, _) = Desk::new(width);
        let blocked = transfer(&mut desk, read_of(server, None)).unwrap();
        let waiting = match blocked {
            Step::Ask(_, waiting) => waiting,
            Step::Done(_) => return Err(TestCaseError::fail("待たなかった")),
        };
        desk.thread = 2;
        Sheet::write(&mut desk.sheet, Va::new(0x1400), &data).unwrap();
        let wrote = transfer(&mut desk, write_of(client, u32::try_from(data.len()).unwrap())).unwrap();
        prop_assert!(matches!(wrote, Step::Done(answer) if answer.value == 1));
        desk.thread = 1;
        prop_assert!(resume(&mut desk, waiting, Woken::TimedOut).is_err());
        let resumed = resume(&mut desk, waiting, Woken::Signaled(0)).unwrap();
        prop_assert!(matches!(resumed, Step::Done(answer) if answer.value == 1));
        prop_assert_eq!(desk.sheet.bytes(0x1200, data.len()), data);
    }

    /// 非同期の端の OVERLAPPED の読みは待たず ERROR_IO_PENDING を返し、書かれていればすぐ済んで合図は下りてから立つ。
    #[test]
    fn an_overlapped_request_does_not_block(data in prop::collection::vec(any::<u8>(), 1..4), first in any::<bool>()) {
        let (mut desk, server, client, key) = Desk::new(Word::Narrow);
        let area = Area { base: Va::new(0x1300), offset: [0, 0], event: 0 };
        if first {
            Sheet::write(&mut desk.sheet, Va::new(0x1400), &data).unwrap();
            transfer(&mut desk, write_of(client, u32::try_from(data.len()).unwrap())).unwrap();
        }
        issued(&mut desk, server).unwrap();
        prop_assert_eq!(desk.flow.signals.last().map(|signal| signal.2), Some(0));
        let started = transfer(&mut desk, read_of(server, Some(area))).unwrap();
        let answer = match started {
            Step::Done(answer) => answer,
            Step::Ask(..) => return Err(TestCaseError::fail("非同期の要求が待った")),
        };
        if first {
            prop_assert_eq!(answer.value, 1);
        } else {
            prop_assert_eq!(answer.error, Some(WinError::IO_PENDING));
            prop_assert_eq!(desk.flow.pipes.askers.len(), 1);
        }
        let later = Later { end: server, link: key, notice: Notice { base: Va::new(0x1300), event: None, silent: false }, buffer: Va::new(0x1200), lamp: desk.flow.pipes.lamp(server).unwrap(), width: Word::Narrow, port: None, quiet: Quiet::default() };
        let done = at_once(&mut desk, &later, Va::new(0x1104), Done::Wrote(data.len())).unwrap();
        prop_assert_eq!(done.value, 1);
    }

    /// 読み書きと流しきりは向きの合う端だけ、触れないバッファは断る。
    #[test]
    fn a_transfer_needs_the_right_end_and_a_touchable_buffer(len in 1u32..8) {
        let (mut desk, server, client, _) = Desk::new(Word::Narrow);
        let touched = Transfer { buffer: Va::new(0x10), ..read_of(server, None) };
        let refused = transfer(&mut desk, touched).unwrap();
        prop_assert!(matches!(refused, Step::Done(answer) if answer.value == 0));
        let unreadable = Transfer { buffer: Va::new(0x10), ..write_of(client, len) };
        let refused = transfer(&mut desk, unreadable).unwrap();
        prop_assert!(matches!(refused, Step::Done(answer) if answer.value == 0));
        let flushed = flush(&mut desk, client).unwrap();
        prop_assert!(matches!(flushed, Step::Done(answer) if answer.value == 1));
    }

    /// サーバーとクライアントの番号は、覚えたものを書く。
    #[test]
    fn a_pipe_names_its_openers(maker in any::<u32>(), caller in any::<u32>()) {
        let (mut desk, server, client, _) = Desk::new(Word::Narrow);
        desk.flow.pipes.claimed(server, maker);
        desk.flow.pipes.claimed(client, caller);
        let out = Va::new(0x1000);
        let served = opener::<GetNamedPipeServerProcessId<u8>>(&mut desk, (Handle(CLIENT), out)).unwrap();
        prop_assert_eq!(served.value, 1);
        prop_assert_eq!(desk.sheet.bytes(0x1000, 4), maker.to_le_bytes());
        let joined = opener::<GetNamedPipeClientProcessId<u8>>(&mut desk, (Handle(SERVER), out)).unwrap();
        prop_assert_eq!(joined.value, 1);
        prop_assert_eq!(desk.sheet.bytes(0x1000, 4), caller.to_le_bytes());
        let null = opener::<GetNamedPipeServerProcessId<u8>>(&mut desk, (Handle(SERVER), Va::new(0))).unwrap();
        prop_assert_eq!(null.error, Some(WinError::INSUFFICIENT_BUFFER));
        prop_assert!(opener::<GetNamedPipeClientProcessId<u8>>(&mut desk, (Handle(SERVER), Va::new(0))).is_err());
    }
}
