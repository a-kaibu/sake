use proptest::prelude::*;

use super::*;

#[derive(Clone, Copy, Debug)]
enum Act {
    Bind(u8, Transport, [u8; 4], u16),
    Listen(u8, Transport),
    Close(u8),
    EndOwnersBelow(u8),
}

fn transport() -> impl Strategy<Value = Transport> {
    prop_oneof![Just(Transport::Stream), Just(Transport::Datagram)]
}

fn act() -> impl Strategy<Value = Act> {
    let address = prop_oneof![Just([0, 0, 0, 0]), Just([127, 0, 0, 1]), Just([127, 0, 0, 2]), Just([8, 8, 8, 8]), Just([224, 0, 0, 1]), Just([255, 255, 255, 255])];
    let port = prop_oneof![Just(0u16), 80u16..83];
    prop_oneof![
        (0u8..6, transport(), address, port).prop_map(|(owner, transport, address, port)| Act::Bind(owner, transport, address, port)),
        (0u8..6, transport()).prop_map(|(owner, transport)| Act::Listen(owner, transport)),
        (0u8..6).prop_map(Act::Close),
        (0u8..6).prop_map(Act::EndOwnersBelow),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_name_comes_back(address: [u8; 4], port: u16) {
        let name = Endpoint { address, port };
        prop_assert_eq!(read(written(name)), (2, name));
    }

    #[test]
    fn the_machine_matches_a_model(acts in prop::collection::vec(act(), 0..40)) {
        let mut machine: Machine<u8> = Machine::default();
        let mut model: Vec<(u8, Transport, Endpoint)> = Vec::new();
        for act in acts {
            match act {
                Act::Bind(owner, transport, address, port) => {
                    let got = machine.bind(owner, transport, Endpoint { address, port });
                    let wanted = if model.iter().any(|&(other, _, _)| other == owner) {
                        Err(Denied::Invalid)
                    } else if address[0] != 127 && address != [0, 0, 0, 0] {
                        Err(Denied::AddressNotAvailable)
                    } else if port != 0 && model.iter().any(|&(_, other, held)| other == transport && held == Endpoint { address, port }) {
                        Err(Denied::AddressInUse)
                    } else {
                        Ok(())
                    };
                    prop_assert_eq!(got, wanted);
                    if let (Ok(()), Some(held)) = (got, machine.name(owner)) {
                        prop_assert_eq!(held.address, address);
                        let ported = if port == 0 { held.port >= 49_152 } else { held.port == port };
                        prop_assert!(ported);
                        prop_assert!(model.iter().all(|&(_, other, taken)| other != transport || taken != held));
                        model.push((owner, transport, held));
                    }
                }
                Act::Listen(owner, transport) => {
                    // 持ち主のソケットの運び方は、bind で決まる。
                    let transport = model.iter().find(|entry| entry.0 == owner).map_or(transport, |entry| entry.1);
                    let wanted = if transport == Transport::Datagram {
                        Err(Denied::OperationNotSupported)
                    } else if model.iter().any(|entry| entry.0 == owner) {
                        Ok(())
                    } else {
                        Err(Denied::Invalid)
                    };
                    prop_assert_eq!(machine.listen(owner, transport, 1), wanted);
                }
                Act::Close(owner) => {
                    machine.close(owner);
                    model.retain(|entry| entry.0 != owner);
                }
                Act::EndOwnersBelow(limit) => {
                    machine.close_where(|owner| owner < limit);
                    model.retain(|entry| entry.0 >= limit);
                }
            }
            for owner in 0u8..6 {
                prop_assert_eq!(machine.name(owner), model.iter().find(|entry| entry.0 == owner).map(|entry| entry.2));
            }
        }
    }
}
