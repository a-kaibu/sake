//! 状態の知らせの順の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;
use sake_winapi::step::{Operation, Step};

use super::{World, send};
use crate::http::send::{NetAsk, Request, ToldSendRequestA};
use crate::http::status::Status;
use crate::http::{Entry, Hinternet, Node};

/// 手続きの番地。
const CALLBACK: u32 = 0x0040_1000;

impl World {
    /// 要求のハンドルに、呼び出し側の値 `context` と知らせの手続きを置く。
    fn watched(&mut self, request: u32, context: u64) -> Option<()> {
        self.handles.set_callback(request, Status { target: CALLBACK, text: Encoding::Ansi })?;
        self.handles.get_mut(request).map(|entry: &mut Entry| entry.context = context)
    }

    /// 知らせを呼びながら送り、呼んだ知らせの番号と答えを返す。
    fn told(&mut self, request: u32, pieces: Vec<usize>) -> Option<(Vec<u32>, u32)> {
        self.reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec();
        self.pieces = pieces;
        let args = (Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0));
        let mut codes = Vec::new();
        let mut step = <ToldSendRequestA as Operation>::start(self.state().lend(), args).ok()?;
        for _ in 0..1000 {
            match step {
                Step::Done(answer) => return Some((codes, answer.value)),
                Step::Ask(ask, next) => {
                    match ask {
                        Request::Tell(invoke) => match invoke.args.get(2) {
                            Some(&Argument::Value(code)) => codes.push(code),
                            _ => return None,
                        },
                        Request::Net(NetAsk::Wait(_)) => self.serve(),
                        Request::Net(NetAsk::Ring | NetAsk::Wake) => {}
                    }
                    step = <ToldSendRequestA as Operation>::resume(self.state().lend(), next, ()).ok()?;
                }
            }
        }
        None
    }
}

proptest! {
    /// 受け取りが何回に分かれても、つないで送って受け取る順は同じで、受け取るたびに 40 と 41 を繰り返す。
    #[test]
    fn notices_are_called_before_the_answer(pieces in prop::collection::vec(1..20usize, 0..8), context in 1..u64::MAX) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.watched(request, context).ok_or_else(|| TestCaseError::fail("callback"))?;
        let (codes, answer) = world.told(request, pieces).ok_or_else(|| TestCaseError::fail("送れない"))?;
        prop_assert_eq!(answer, 1);
        let (head, received) = codes.split_at(codes.len().min(7));
        prop_assert_eq!(head, [80, 10, 11, 20, 21, 30, 31]);
        prop_assert!(!received.is_empty() && received.chunks(2).all(|pair| pair == [40, 41]), "{:?}", received);
    }

    /// 呼び出し側の値が 0 なら知らせない。
    #[test]
    fn a_zero_context_is_not_told(pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let request = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.watched(request, 0).ok_or_else(|| TestCaseError::fail("callback"))?;
        let (codes, answer) = world.told(request, pieces).ok_or_else(|| TestCaseError::fail("送れない"))?;
        prop_assert_eq!(answer, 1);
        prop_assert!(codes.is_empty());
    }
}

#[test]
fn a_callback_is_copied_to_children_made_later() {
    let mut world = World::new().expect("world");
    let (session, connection) = world.open().expect("open");
    let status = Status { target: CALLBACK, text: Encoding::Ansi };
    assert_eq!(world.handles.set_callback(session, status), Some(0));
    let earlier = world.request(connection).expect("request");
    assert_eq!(world.handles.set_callback(earlier, status), Some(0));
    assert_eq!(world.handles.set_callback(session, status), Some(CALLBACK));
    assert_eq!(world.handles.set_callback(connection, Status { target: 0, ..status }), Some(0));
    let node = Node::Internet { agent: Vec::new(), asynchronous: false };
    let child = world.handles.insert(Entry { parent: session, timeouts: crate::http::Timeouts::default(), context: 0, node }).expect("insert");
    assert_eq!(world.handles.set_callback(child, status), Some(CALLBACK));
}

#[test]
fn a_send_without_a_callback_tells_nothing() {
    let mut world = World::new().expect("world");
    let (_, connection) = world.open().expect("open");
    let request = world.request(connection).expect("request");
    assert_eq!(send(&mut world, request, b"ok", Vec::new()), Some(1));
    assert!(world.handles.take_notices().is_empty());
}
