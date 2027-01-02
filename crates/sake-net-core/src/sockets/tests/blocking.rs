//! 待つ呼び出し (connect・accept・send・recv・sendto・recvfrom・select) を、任意の順の呼び出しで模型と比べる。

use std::collections::VecDeque;

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags, Number, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::FdSetAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::World;
use crate::address::calls::tests::{memory, process};
use crate::inet::Endpoint;
use crate::sockets::blocking::{Blocking, SocketAsk};
use crate::sockets::waiting::Next;
use crate::sockets::{connect::{Accept, Connect}, datagram::{RecvFrom, SendTo}};
use crate::sockets::select::Select;
use crate::sockets::stream::{MSG_PEEK, Recv, Send};
use crate::sockets::{done, failed};
use crate::winsock::written;

/// 名前を書いておく番地。
const NAME: u32 = 0x1000;
/// 長さの入れ物。
const LENGTH: u32 = 0x1010;
/// 送る中身。
const OUT: u32 = 0x1100;
/// 受ける入れ物。
const IN: u32 = 0x1200;
/// 集合。
const SET: u32 = 0x1300;

/// 呼び出しの終わり方。
#[derive(Debug, PartialEq)]
enum End {
    Answer(Answer),
    /// 待ちに入った (続きと期限)。
    Blocked(Next, Option<u64>),
}

struct Sim {
    world: World,
    memory: BTreeMap<u32, u8>,
    now: u64,
    rings: u32,
    made: u32,
}

impl Sim {
    fn new() -> Self {
        let mut memory = memory(NAME, 0x400);
        for (at, byte) in (LENGTH..).zip(16_u32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        Self { world: World::default(), memory, now: 0, rings: 0, made: 0 }
    }

    fn blocking(&mut self) -> Blocking<'_> {
        let guest = Guest::new(&mut self.memory, process());
        Blocking { winsock: self.world.winsock(1), guest, now: self.now, word: Word::Narrow }
    }

    fn settle<O>(&mut self, mut step: Result<Step<SocketAsk, Next>, Halt>) -> Result<End, Halt>
    where
        O: for<'a> Operation<State<'a> = Blocking<'a>, Ask = SocketAsk, Next = Next>,
    {
        loop {
            let (ask, next) = match step? {
                Step::Done(answer) => return Ok(End::Answer(answer)),
                Step::Ask(ask, next) => (ask, next),
            };
            match ask {
                SocketAsk::Ring => self.rings = self.rings.wrapping_add(1),
                SocketAsk::Made => self.made = self.made.wrapping_add(1),
                SocketAsk::Wait(deadline) => return Ok(End::Blocked(next, deadline)),
            }
            step = O::resume(self.blocking(), next, ());
        }
    }

    fn call<O>(&mut self, args: O::Args) -> Result<End, Halt>
    where
        O: for<'a> Operation<State<'a> = Blocking<'a>, Ask = SocketAsk, Next = Next>,
    {
        let step = O::start(self.blocking(), args);
        self.settle::<O>(step)
    }

    /// 待ちに入った呼び出しを起こす。
    fn woken<O>(&mut self, next: Next) -> Result<End, Halt>
    where
        O: for<'a> Operation<State<'a> = Blocking<'a>, Ask = SocketAsk, Next = Next>,
    {
        let step = O::resume(self.blocking(), next, ());
        self.settle::<O>(step)
    }

    fn socket(&mut self, kind: u32) -> u32 {
        self.world.socket(1, kind).unwrap().value
    }

    /// 127.0.0.1 の `port` を持たせる。
    fn bind(&mut self, socket: u32, port: u16) {
        let key = self.world.winsock(1).find(socket).unwrap().unwrap();
        let owner = self.world.winsock(1).owner(key);
        let transport = self.world.winsock(1).traits(key).unwrap().0;
        self.world.machine.bind(owner, transport, Endpoint { address: [127, 0, 0, 1], port }).unwrap();
    }

    fn put(&mut self, at: u32, bytes: &[u8]) {
        for (at, byte) in (at..).zip(bytes) {
            self.memory.insert(at, *byte);
        }
    }

    fn got(&self, at: u32, len: u32) -> Vec<u8> {
        (at..at.wrapping_add(len)).map(|at| *self.memory.get(&at).unwrap()).collect()
    }

    fn name(&mut self, port: u16) {
        self.put(NAME, &written(Endpoint { address: [127, 0, 0, 1], port }));
    }

    /// つながった二つ (繋いだ側と受けた側)。
    fn pair(&mut self) -> (u32, u32) {
        let (listener, client) = (self.socket(1), self.socket(1));
        self.bind(listener, 5000);
        let key = self.world.winsock(1).find(listener).unwrap().unwrap();
        let owner = self.world.winsock(1).owner(key);
        self.world.machine.listen(owner, crate::inet::Transport::Stream, 4).unwrap();
        self.name(5000);
        self.call::<Connect>((SocketHandle(client), Va::new(NAME), DataLength(16))).unwrap();
        let End::Answer(accepted) = self.call::<Accept>((SocketHandle(listener), Va::new(0), Va::new(0))).unwrap() else { panic!("受け付けが待った") };
        (client, accepted.value)
    }

    fn set_nonblocking(&mut self, socket: u32) {
        let key = self.world.winsock(1).find(socket).unwrap().unwrap();
        self.world.winsock(1).entry(key).unwrap().nonblocking = true;
    }
}

fn sent(count: u32) -> End {
    End::Answer(Answer::fail(WinError::SUCCESS, count))
}

proptest! {
    /// 流れは送った順のバイト列で、受けは入れ物の大きさまで、MSG_PEEK は消さない。空なら待たないソケットは WSAEWOULDBLOCK。
    #[test]
    fn a_stream_is_a_byte_queue(calls in proptest::collection::vec(prop_oneof![
        proptest::collection::vec(any::<u8>(), 1..20).prop_map(Ok),
        (0..30_u32, any::<bool>()).prop_map(Err),
    ], 0..30)) {
        let mut sim = Sim::new();
        let (client, server) = sim.pair();
        sim.set_nonblocking(server);
        let mut queue: VecDeque<u8> = VecDeque::new();
        for call in calls {
            match call {
                Ok(bytes) => {
                    sim.put(OUT, &bytes);
                    let len = u32::try_from(bytes.len()).unwrap();
                    prop_assert_eq!(sim.call::<Send>((SocketHandle(client), Va::new(OUT), DataLength(len), Flags(0))), Ok(sent(len)));
                    queue.extend(bytes);
                }
                Err((room, peek)) => {
                    let flags = if peek { MSG_PEEK } else { 0 };
                    let answer = sim.call::<Recv>((SocketHandle(server), Va::new(IN), DataLength(room), Flags(flags))).unwrap();
                    if queue.is_empty() {
                        prop_assert_eq!(answer, End::Answer(failed(WinError::WSA_WOULD_BLOCK)));
                        continue;
                    }
                    let take = usize::try_from(room).unwrap().min(queue.len());
                    let count = u32::try_from(take).unwrap();
                    prop_assert_eq!(answer, sent(count));
                    prop_assert_eq!(sim.got(IN, count), queue.iter().take(take).copied().collect::<Vec<_>>());
                    if !peek {
                        queue.drain(..take);
                    }
                }
            }
        }
    }

    /// 待ちに入った recv は、送りで起こすと届いた中身を返し、閉じたソケットなら WSAECONNABORTED。
    #[test]
    fn a_blocked_receive_wakes(bytes in proptest::collection::vec(any::<u8>(), 1..20), closed in any::<bool>()) {
        let mut sim = Sim::new();
        let (client, server) = sim.pair();
        let End::Blocked(next, deadline) = sim.call::<Recv>((SocketHandle(server), Va::new(IN), DataLength(64), Flags(0))).unwrap() else { panic!("待たない") };
        prop_assert_eq!(deadline, None);
        sim.put(OUT, &bytes);
        let len = u32::try_from(bytes.len()).unwrap();
        prop_assert_eq!(sim.call::<Send>((SocketHandle(client), Va::new(OUT), DataLength(len), Flags(0))), Ok(sent(len)));
        if closed {
            sim.world.close(server).unwrap();
            prop_assert_eq!(sim.woken::<Recv>(next), Ok(End::Answer(failed(WinError::WSA_CONNECTION_ABORTED))));
        } else {
            prop_assert_eq!(sim.woken::<Recv>(next), Ok(sent(len)));
            prop_assert_eq!(sim.got(IN, len), bytes);
        }
    }

    /// 列が空の accept は待ち、接続で起こすと作ったソケットを一つ覚えて返す。閉じていれば WSAEINTR。
    #[test]
    fn a_blocked_accept_wakes(closed in any::<bool>()) {
        let mut sim = Sim::new();
        let (listener, client) = (sim.socket(1), sim.socket(1));
        sim.bind(listener, 5000);
        let key = sim.world.winsock(1).find(listener).unwrap().unwrap();
        let owner = sim.world.winsock(1).owner(key);
        sim.world.machine.listen(owner, crate::inet::Transport::Stream, 4).unwrap();
        let End::Blocked(next, _) = sim.call::<Accept>((SocketHandle(listener), Va::new(0), Va::new(0))).unwrap() else { panic!("待たない") };
        if closed {
            sim.world.close(listener).unwrap();
            prop_assert_eq!(sim.woken::<Accept>(next), Ok(End::Answer(failed(WinError::WSA_INTERRUPTED))));
        } else {
            sim.name(5000);
            prop_assert_eq!(sim.call::<Connect>((SocketHandle(client), Va::new(NAME), DataLength(16))), Ok(End::Answer(done())));
            let made = sim.made;
            let End::Answer(accepted) = sim.woken::<Accept>(next).unwrap() else { panic!("待った") };
            prop_assert_eq!(accepted.error, Some(WinError::SUCCESS));
            prop_assert!(sim.world.winsock(1).find(accepted.value).unwrap().is_ok());
            prop_assert_eq!(sim.made, made.wrapping_add(1));
        }
    }

    /// いない相手への接続は期限まで待ち、期限が来ると WSAECONNREFUSED。待たないソケットは WSAEWOULDBLOCK。
    #[test]
    fn a_refused_connect_fails_later(nonblocking in any::<bool>(), port in 6000..6010_u16) {
        let mut sim = Sim::new();
        let client = sim.socket(1);
        if nonblocking {
            sim.set_nonblocking(client);
        }
        sim.name(port);
        let started = sim.call::<Connect>((SocketHandle(client), Va::new(NAME), DataLength(16))).unwrap();
        if nonblocking {
            prop_assert_eq!(started, End::Answer(failed(WinError::WSA_WOULD_BLOCK)));
        } else {
            let End::Blocked(next, Some(deadline)) = started else { panic!("期限の無い待ち") };
            prop_assert!(deadline > 0);
            let End::Blocked(again, _) = sim.woken::<Connect>(next).unwrap() else { panic!("早すぎる答え") };
            sim.now = deadline;
            prop_assert_eq!(sim.woken::<Connect>(again), Ok(End::Answer(failed(WinError::WSA_CONNECTION_REFUSED))));
        }
    }

    /// 伝文は一つずつ届き、入れ物が小さければ入る分を書いて WSAEMSGSIZE で残りを捨てる。
    #[test]
    fn datagrams_keep_their_bounds(first in proptest::collection::vec(any::<u8>(), 1..20), room in 0..30_u32) {
        let mut sim = Sim::new();
        let (from, to) = (sim.socket(2), sim.socket(2));
        sim.bind(from, 5001);
        sim.bind(to, 5002);
        sim.set_nonblocking(to);
        sim.name(5002);
        sim.put(OUT, &first);
        let len = u32::try_from(first.len()).unwrap();
        let out = sim.call::<SendTo>((SocketHandle(from), Va::new(OUT), DataLength(len), Flags(0), Va::new(NAME), DataLength(16)));
        prop_assert_eq!(out, Ok(sent(len)));
        let answer = sim.call::<RecvFrom>((SocketHandle(to), Va::new(IN), DataLength(room), Flags(0), Va::new(NAME), Va::new(LENGTH))).unwrap();
        let expected = if len > room { End::Answer(failed(WinError::WSA_MESSAGE_SIZE)) } else { sent(len) };
        prop_assert_eq!(answer, expected);
        let written_len = len.min(room);
        prop_assert_eq!(sim.got(IN, written_len), first.into_iter().take(usize::try_from(written_len).unwrap()).collect::<Vec<_>>());
        prop_assert_eq!(sim.got(NAME, 16), written(Endpoint { address: [127, 0, 0, 1], port: 5001 }).to_vec());
        let again = sim.call::<RecvFrom>((SocketHandle(to), Va::new(IN), DataLength(room), Flags(0), Va::new(0), Va::new(0))).unwrap();
        prop_assert_eq!(again, End::Answer(failed(WinError::WSA_WOULD_BLOCK)));
    }

    /// select は読めるソケットだけを残して数を返し、期限が来れば 0。
    #[test]
    fn select_counts_the_readable(data in any::<bool>(), micros in 1..1000_u32) {
        let mut sim = Sim::new();
        let (client, server) = sim.pair();
        if data {
            sim.put(OUT, &[1]);
            sim.call::<Send>((SocketHandle(client), Va::new(OUT), DataLength(1), Flags(0))).unwrap();
        }
        let set: Vec<u8> = [1, server].into_iter().flat_map(u32::to_le_bytes).collect();
        sim.put(SET, &set);
        let time: Vec<u8> = [0, micros].into_iter().flat_map(u32::to_le_bytes).collect();
        sim.put(SET.wrapping_add(16), &time);
        let asked = (Number(0), FdSetAt::narrow(Va::new(SET)), FdSetAt::narrow(Va::new(0)), FdSetAt::narrow(Va::new(0)), Va::new(SET.wrapping_add(16)));
        let answer = sim.call::<Select>(asked).unwrap();
        if data {
            prop_assert_eq!(answer, sent(1));
            prop_assert_eq!(sim.got(SET, 8), set);
        } else {
            let End::Blocked(next, Some(deadline)) = answer else { panic!("待たない") };
            prop_assert_eq!(deadline, u64::from(micros).wrapping_mul(1000));
            sim.now = deadline;
            prop_assert_eq!(sim.woken::<Select>(next), Ok(sent(0)));
            prop_assert_eq!(sim.got(SET, 4), vec![0; 4]);
        }
    }
}
