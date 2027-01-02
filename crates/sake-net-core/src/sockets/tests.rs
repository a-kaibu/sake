//! ソケットの作る・閉じる・番地の関数を、任意の順の呼び出しで模型と比べる。

mod blocking;
mod name;
mod small;
mod wsa;
mod ioctl;
mod pieces;

use proptest::prelude::*;
use sake_kernel32_core::handles::{Handle, Handles, NetOwner, Object};
use sake_ordered::BTreeMap;
use sake_winapi::args::{AddressFamily, Capacity, DataLength, IoctlCode, Number, Protocol, SockOptLevel, SockOptName, SocketHandle, SocketKind};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::bound::{Naming, bind, getsockname, listen};
use super::make::{Making, Marks, closesocket, socket};
use super::options::{Options, getsockopt, ioctlsocket, setsockopt};
use super::{Table, Winsock, destination, done, error_of, error_of_denied, failed, too_short, write_name};
use crate::address::calls::tests::{memory, process};
use crate::cases::Ws2_32Case;
use crate::inet::{Endpoint, Transport};
use crate::socket::{Family, Refusal};
use crate::winsock::{Denied, Machine, written};

/// ソケットの関数が借りる状態の全て。
#[derive(Default)]
struct World {
    table: Table,
    handles: Handles,
    machine: Machine<NetOwner>,
    made: u32,
}

struct Count<'a>(&'a mut u32);

impl Marks for Count<'_> {
    fn socket_made(&mut self) {
        *self.0 = self.0.wrapping_add(1);
    }
}

impl World {
    fn winsock(&mut self, started: u32) -> Winsock<'_> {
        Winsock { started, table: &mut self.table, handles: &mut self.handles, machine: &mut self.machine, process: process() }
    }

    /// closesocket し、ハンドルが消えたソケットの番地と port を返す (実行を組み立てる側がすること)。
    fn close(&mut self, number: u32) -> Result<Answer, Halt> {
        let held = self.handles.get(Handle(number));
        let answer = closesocket(self.winsock(1), (SocketHandle(number),));
        if let Some(Object::Socket(key)) = held {
            self.machine.close(NetOwner::Guest(process(), key));
        }
        answer
    }

    fn socket(&mut self, started: u32, kind: u32) -> Result<Answer, Halt> {
        let World { table, handles, machine, made } = self;
        let winsock = Winsock { started, table, handles, machine, process: process() };
        let mut memory = memory(0, 0);
        socket(Making { winsock, marks: Count(made), guest: Guest::new(&mut memory, process()) }, (AddressFamily(2), SocketKind(kind), Protocol(0)))
    }
}

/// 一つの呼び出し。番号は作ったソケットの何番目かで選ぶ。
#[derive(Clone, Copy, Debug)]
enum Call {
    Make(bool),
    Close(u8),
    Bind(u8, u16),
    Listen(u8),
    Name(u8),
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        any::<bool>().prop_map(Call::Make),
        (0..6_u8).prop_map(Call::Close),
        (0..6_u8, 5000..5003_u16).prop_map(|(which, port)| Call::Bind(which, port)),
        (0..6_u8).prop_map(Call::Listen),
        (0..6_u8).prop_map(Call::Name),
    ]
}

/// 模型のソケット。
#[derive(Clone, Copy)]
struct Kept {
    stream: bool,
    port: Option<u16>,
}

proptest! {
    /// 任意の順の socket・closesocket・bind・listen・getsockname の答えは、番号と port の模型と合う。
    #[test]
    fn calls_match_the_model(calls in proptest::collection::vec(call(), 0..40)) {
        let mut world = World::default();
        let mut handles: Vec<u32> = Vec::new();
        let mut open: BTreeMap<u32, Kept> = BTreeMap::new();
        for call in calls {
            let chosen = |which: u8| handles.get(usize::from(which)).copied().unwrap_or(0xFFF0);
            match call {
                Call::Make(stream) => {
                    let made = world.made;
                    let answer = world.socket(1, if stream { 1 } else { 2 }).unwrap();
                    prop_assert_eq!(answer.error, Some(WinError::SUCCESS));
                    prop_assert_eq!(world.made, made.wrapping_add(1));
                    handles.push(answer.value);
                    open.insert(answer.value, Kept { stream, port: None });
                }
                Call::Close(which) => {
                    let number = chosen(which);
                    let answer = world.close(number).unwrap();
                    let expected = if open.remove(&number).is_some() { done() } else { failed(WinError::WSA_NOT_SOCKET) };
                    prop_assert_eq!(answer, expected);
                    prop_assert!(world.handles.get(Handle(number)).is_none());
                }
                Call::Bind(which, port) => {
                    let number = chosen(which);
                    let name = written(Endpoint { address: [127, 0, 0, 1], port });
                    let mut memory = memory(0x100, 16);
                    for (at, byte) in (0x100_u32..).zip(name) {
                        memory.insert(at, byte);
                    }
                    let guest = Guest::new(&mut memory, process());
                    let answer = bind(Naming { winsock: world.winsock(1), guest }, (SocketHandle(number), Va::new(0x100), DataLength(16))).unwrap();
                    let taken = open.get(&number).is_some_and(|kept| open.values().any(|other| other.stream == kept.stream && other.port == Some(port)));
                    let expected = match open.get_mut(&number) {
                        None => failed(WinError::WSA_NOT_SOCKET),
                        Some(kept) if kept.port.is_some() => failed(WinError::WSA_INVALID),
                        Some(_) if taken => failed(WinError::WSA_ADDRESS_IN_USE),
                        Some(kept) => {
                            kept.port = Some(port);
                            done()
                        }
                    };
                    prop_assert_eq!(answer, expected);
                }
                Call::Listen(which) => {
                    let number = chosen(which);
                    let answer = listen(world.winsock(1), (SocketHandle(number), Number(1))).unwrap();
                    let expected = match open.get(&number) {
                        None => failed(WinError::WSA_NOT_SOCKET),
                        Some(Kept { stream: false, .. }) => failed(WinError::WSA_OPERATION_NOT_SUPPORTED),
                        Some(Kept { port: None, .. }) => failed(WinError::WSA_INVALID),
                        Some(_) => done(),
                    };
                    prop_assert_eq!(answer, expected);
                }
                Call::Name(which) => {
                    let number = chosen(which);
                    let mut memory = memory(0x100, 20);
                    memory.insert(0x110, 16);
                    for at in 0x111..0x114 {
                        memory.insert(at, 0);
                    }
                    let guest = Guest::new(&mut memory, process());
                    let answer = getsockname(Naming { winsock: world.winsock(1), guest }, (SocketHandle(number), Va::new(0x100), Va::new(0x110))).unwrap();
                    match open.get(&number) {
                        None => prop_assert_eq!(answer, failed(WinError::WSA_NOT_SOCKET)),
                        Some(Kept { port: None, .. }) => prop_assert_eq!(answer, failed(WinError::WSA_INVALID)),
                        Some(Kept { port: Some(port), .. }) => {
                            prop_assert_eq!(answer, done());
                            let expected = written(Endpoint { address: [127, 0, 0, 1], port: *port });
                            for (at, byte) in (0x100_u32..).zip(expected) {
                                prop_assert_eq!(memory.get(&at), Some(&byte));
                            }
                        }
                    }
                }
            }
        }
    }

    /// 始めていなければ、どの関数も WSANOTINITIALISED で、何も作らない。
    #[test]
    fn nothing_works_before_startup(number in any::<u32>()) {
        let mut world = World::default();
        let expected = failed(WinError::WSA_NOT_INITIALISED);
        prop_assert_eq!(world.socket(0, 1), Ok(expected));
        prop_assert_eq!(closesocket(world.winsock(0), (SocketHandle(number),)), Ok(expected));
        prop_assert_eq!(listen(world.winsock(0), (SocketHandle(number), Number(1))), Ok(expected));
        prop_assert_eq!(world.made, 0);
    }

    /// ioctlsocket は FIONBIO のほかの知らない命令を扱わない。
    #[test]
    fn other_commands_are_refused(command in any::<u32>()) {
        prop_assume!(command != 0x8004_667E && command != 0x4004_667F);
        let mut world = World::default();
        let number = world.socket(1, 1).unwrap().value;
        let mut memory = memory(0x100, 4);
        let guest = Guest::new(&mut memory, process());
        let state = Options { winsock: world.winsock(1), guest, now: 0 };
        prop_assert_eq!(ioctlsocket(state, (SocketHandle(number), IoctlCode(command), Va::new(0x100))), Err(Halt::Refused(Ws2_32Case::UnmeasuredSocketCommand.into())));
    }
}

proptest! {
    /// 拒む理由の番号はどれも WSA の番号の範囲で、通信の表の理由は互いに違う。
    #[test]
    fn every_refusal_has_a_winsock_number(which in 0..5_usize, other in 0..14_usize, more in 0..14_usize) {
        let refusals = [Refusal::Invalid, Refusal::Fault, Refusal::FamilyNotSupported, Refusal::ProtocolNotSupported, Refusal::KindNotSupported];
        let denials = [
            Denied::Invalid,
            Denied::AddressInUse,
            Denied::AddressNotAvailable,
            Denied::OperationNotSupported,
            Denied::WouldBlock,
            Denied::AlreadyConnecting,
            Denied::AlreadyConnected,
            Denied::NotConnected,
            Denied::Shutdown,
            Denied::Aborted,
            Denied::Reset,
            Denied::MessageTooLong,
            Denied::Forbidden,
            Denied::NetworkUnreachable,
        ];
        let number = |error: WinError| error.number();
        prop_assert!((10000..11000).contains(&number(error_of(refusals[which]))));
        prop_assert!((10000..11000).contains(&number(error_of_denied(denials[other]))));
        prop_assert_eq!(number(error_of_denied(denials[other])) == number(error_of_denied(denials[more])), other == more);
    }

    /// 宛先と長さの入れ物の読み方と、番地の書き方は、長さ 16 を境に変わる。
    #[test]
    fn names_need_sixteen_bytes(length in 0..40_u32, port in any::<u16>()) {
        let endpoint = Endpoint { address: [127, 0, 0, 1], port };
        let mut memory = memory(0x100, 36);
        for (at, byte) in (0x100_u32..).zip(written(endpoint).into_iter().chain(length.to_le_bytes())) {
            memory.insert(at, byte);
        }
        let mut guest = Guest::new(&mut memory, process());
        let short = length < 16;
        prop_assert_eq!(too_short(&mut guest, Va::new(0x110)), Ok(short));
        let expected = if short { Err(WinError::WSA_FAULT) } else { Ok(endpoint) };
        prop_assert_eq!(destination(&mut guest, (Va::new(0x100), length)), Ok(expected));
        let answer = write_name(&mut guest, (Va::new(0x114), Va::new(0x110)), endpoint);
        prop_assert_eq!(answer, Ok(if short { failed(WinError::WSA_FAULT) } else { done() }));
    }

    /// TCP_NODELAY は設定した値の初めのバイトのとおりに読め、UDP のソケットは WSAEINVAL。
    #[test]
    fn nodelay_is_read_back(first in any::<u8>(), stream in any::<bool>()) {
        let mut world = World::default();
        let number = world.socket(1, if stream { 1 } else { 2 }).unwrap().value;
        let opened = world.winsock(1).opened(number).unwrap().unwrap();
        prop_assert_eq!(opened.transport == Transport::Stream, stream);
        prop_assert_eq!(world.winsock(1).traits(opened.key), Ok((opened.transport, Family::Inet)));
        let mut memory = memory(0x100, 16);
        memory.insert(0x100, first);
        for (at, byte) in (0x104_u32..).zip(4_u32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let asked = (SocketHandle(number), SockOptLevel(6), SockOptName(1));
        let guest = Guest::new(&mut memory, process());
        let set = setsockopt(Options { winsock: world.winsock(1), guest, now: 0 }, (asked.0, asked.1, asked.2, Va::new(0x100), Capacity(1)));
        prop_assert_eq!(set, Ok(if stream { done() } else { failed(WinError::WSA_INVALID) }));
        let guest = Guest::new(&mut memory, process());
        let got = getsockopt(Options { winsock: world.winsock(1), guest, now: 0 }, (asked.0, asked.1, asked.2, Va::new(0x108), Va::new(0x104)));
        prop_assert_eq!(got, Ok(if stream { done() } else { failed(WinError::WSA_INVALID) }));
        if stream {
            prop_assert_eq!(memory.get(&0x108), Some(&u8::from(first != 0)));
        }
    }
}
