use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;

use super::{BUFFER, COUNT, World, process};
use crate::http::head::Head;
use crate::http::response::Response;
use crate::http::send::{ReadFile, SendRequestA};
use crate::http::transfer::{Destination, Goal, Journey, Line, Pumped};
use crate::http::{Entry, Hinternet, Node, Timeouts};

impl World {
    /// 本文を終わりまで読む。
    pub(super) fn read_all(&mut self, request: u32) -> Option<Vec<u8>> {
        let mut body = Vec::new();
        loop {
            let args = (Hinternet(request), Va::new(BUFFER), Number(5), Va::new(COUNT));
            if self.drive::<ReadFile>(args)? != 1 {
                return None;
            }
            let count = self.word(COUNT);
            if count == 0 {
                return Some(body);
            }
            body.extend((BUFFER..).take(sake_num::host_len(count)).filter_map(|at| self.memory.get(&at).copied()));
        }
    }

    /// 要求の RELOAD を外す。
    fn plain(&mut self, request: u32) {
        if let Some(Entry { node: Node::Request { flags, .. }, .. }) = self.handles.get_mut(request) {
            *flags = 0;
        }
    }
}

proptest! {
    #[test]
    fn a_fresh_answer_is_served_again(body in prop::collection::vec(any::<u8>(), 1..60), pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let (_, connection) = world.open().ok_or_else(|| TestCaseError::fail("open"))?;
        let first = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.plain(first);
        world.reply = [format!("HTTP/1.1 200 OK\r\nCache-Control: max-age=60\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes(), &body].concat();
        world.pieces = pieces;
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(first), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
        prop_assert_eq!(world.read_all(first), Some(body.clone()));
        let second = world.request(connection).ok_or_else(|| TestCaseError::fail("request"))?;
        world.plain(second);
        world.reply = b"HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n".to_vec();
        prop_assert_eq!(world.drive::<SendRequestA>((Hinternet(second), Va::new(0), Number(0), Va::new(0), Number(0))), Some(1));
        prop_assert_eq!(world.read_all(second), Some(body));
        prop_assert_eq!(world.accepted, 1);
    }

    #[test]
    fn a_replayed_answer_needs_no_connection(body in prop::collection::vec(any::<u8>(), 0..60)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let journey = Journey { session: 4, target: Destination { host: b"nowhere".to_vec(), port: 80, secure: false, ignored: sake_net_core::inet::outbound::Checks::default() }, bytes: Vec::new(), headless: false, timeouts: Timeouts::default() };
        let World { exchanges, net, .. } = &mut world;
        let mut line = Line { net, process: process(), now: 0, changed: false };
        exchanges.replay(&mut line, 8, journey, Response::replayed(Some((Head::simple(), body.clone()))));
        prop_assert_eq!(exchanges.pump(&mut line, 8, Goal::Body(usize::MAX)), Some(Ok(Pumped::Done)));
        prop_assert!(!line.changed);
        let flight = exchanges.flight(8).ok_or_else(|| TestCaseError::fail("flight"))?;
        prop_assert_eq!(flight.take(usize::MAX), body);
        prop_assert!(flight.response.drained());
    }
}
