//! よその機械の名前を引いて、引けた番地へ順につなぐ。引くのも運ぶのも呼ぶ側の役を、この試験がする。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::handles::NetOwner;
use sake_net_core::inet::Endpoint;
use sake_net_core::inet::attempts::Unreached;
use sake_net_core::inet::outbound::Outbound;
use sake_net_core::winsock::Machine;
use sake_net_core::winsock::outside::Resolver;
use sake_net_core::winsock::resolve::Found;
use sake_winapi::error::WinError;

use super::Timeouts;
use super::transfer::{Destination, Exchanges, Goal, Journey, Line, Pumped};

const REPLY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

pub(super) fn line(net: &mut Machine<NetOwner>) -> Line<'_> {
    Line { net, process: ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)), now: 0, changed: false }
}

fn journey(host: &str) -> Journey {
    let target = Destination { host: host.as_bytes().to_vec(), port: 80, secure: false, ignored: sake_net_core::inet::outbound::Checks::default() };
    Journey { session: 1, target, bytes: b"GET / HTTP/1.1\r\n\r\n".to_vec(), headless: false, timeouts: Timeouts::default() }
}

pub(super) fn pumped(net: &mut Machine<NetOwner>, exchanges: &mut Exchanges, request: u32) -> Option<Pumped> {
    exchanges.pump(&mut line(net), request, Goal::Body(usize::MAX))?.ok()
}

proptest! {
    /// 名前の引けた番地のうち、初めの `dead` 個に届かなくても、次の番地で返事を受け取る。同じ名前の次の要求は引き直さずに接続を使い回す。
    #[test]
    fn a_name_is_looked_up_and_its_addresses_are_tried(dead in 0usize..3) {
        let mut net: Machine<NetOwner> = Machine::default();
        net.open_network([192, 0, 2, 1]);
        let mut exchanges = Exchanges::default();
        prop_assert!(exchanges.start(&mut line(&mut net), 7, journey("example.test")));
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Blocked(None)));
        let asked = net.lookups();
        prop_assert_eq!(asked.iter().map(|(_, name)| name.as_slice()).collect::<Vec<_>>(), vec![b"example.test".as_slice()]);
        let four: Vec<[u8; 4]> = (1..=3).map(|last| [203, 0, 113, last]).collect();
        for (lookup, _) in asked {
            net.resolved(lookup, Found { four: four.clone(), six: false, canonical: None });
        }
        let mut tried = Vec::new();
        let socket = loop {
            pumped(&mut net, &mut exchanges, 7);
            let Some((dialer, to)) = net.dials().pop() else { return Err(TestCaseError::fail("つなぎが頼まれていない")) };
            tried.push(to);
            if tried.len() > dead {
                break net.dialled(dialer, Endpoint { address: [192, 0, 2, 1], port: 50000 }).map_err(|_| TestCaseError::fail("表が食い違う"))?;
            }
            net.unreached(dialer, Unreached::Refused);
        };
        let wanted: Vec<Endpoint> = four.iter().take(dead.saturating_add(1)).map(|&address| Endpoint { address, port: 80 }).collect();
        prop_assert_eq!(tried, wanted);
        let Some(socket) = socket else { return Err(TestCaseError::fail("接続が捨てられた")) };
        for request in [7, 8] {
            if request == 8 {
                prop_assert!(exchanges.start(&mut line(&mut net), 8, journey("example.test")));
                prop_assert!(net.lookups().is_empty());
            }
            pumped(&mut net, &mut exchanges, request);
            let mut sent = [0; 64];
            prop_assert_eq!(Outbound::receive(&mut net, &socket, &mut sent).ok(), Some(18));
            prop_assert_eq!(Outbound::send(&mut net, &socket, REPLY).ok(), Some(REPLY.len()));
            prop_assert_eq!(pumped(&mut net, &mut exchanges, request), Some(Pumped::Done));
            prop_assert!(net.dials().is_empty());
        }
    }

    /// 引けない名前と IPv6 の番地しか無い名前は 12007。外との通信が無ければ引かずに 12007。
    #[test]
    fn a_name_without_an_address_fails(six: bool, networked: bool) {
        let mut net: Machine<NetOwner> = Machine::default();
        if networked {
            net.open_network([192, 0, 2, 1]);
        }
        let mut exchanges = Exchanges::default();
        prop_assert!(exchanges.start(&mut line(&mut net), 7, journey("example.test")));
        for (lookup, _) in net.lookups() {
            net.resolved(lookup, Found { four: Vec::new(), six, canonical: None });
        }
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Failed(WinError::code::<12007>())));
    }

    /// 空の区切りのある名前は引かずに 123。
    #[test]
    fn a_name_with_an_empty_label_is_refused(left in "[a-z]{1,8}", right in "[a-z]{1,8}") {
        let mut net: Machine<NetOwner> = Machine::default();
        net.open_network([192, 0, 2, 1]);
        let mut exchanges = Exchanges::default();
        let name = [left.as_str(), "..", right.as_str()].concat();
        let started = exchanges.start(&mut line(&mut net), 7, journey(&name));
        prop_assert!(started);
        prop_assert!(net.lookups().is_empty());
        prop_assert_eq!(pumped(&mut net, &mut exchanges, 7), Some(Pumped::Failed(WinError::code::<123>())));
    }

    /// 答えを待つ要求を捨てると、問いも止める。
    #[test]
    fn a_dropped_request_stops_its_lookup(request: u32) {
        let mut net: Machine<NetOwner> = Machine::default();
        net.open_network([192, 0, 2, 1]);
        let mut exchanges = Exchanges::default();
        prop_assert!(exchanges.start(&mut line(&mut net), request, journey("example.test")));
        exchanges.drop_flight(&mut line(&mut net), request);
        prop_assert!(net.lookups().is_empty());
    }
}
