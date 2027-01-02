use proptest::prelude::*;

use super::*;

#[test]
fn the_type_carries_the_flags() {
    let local = |kind, protocol| made(Asked { domain: LOCAL, kind, protocol });
    assert_eq!(local(STREAM | NONBLOCK | CLOSE_ON_EXEC, 0), Ok(Some(Made { kind: Kind::Stream, close_on_exec: true, nonblocking: true })));
    assert_eq!(local(RAW, LOCAL).map(|made| made.map(|made| made.kind)), Ok(Some(Kind::Datagram)));
    assert_eq!(local(PACKET, 0).map(|made| made.map(|made| made.kind)), Ok(Some(Kind::Packet)));
    assert_eq!(local(4, 0), Err(Errno::KindNotSupported));
    assert_eq!(local(STREAM, 2), Err(Errno::ProtocolNotSupported));
    assert_eq!(local(STREAM | 0x10, 0), Err(Errno::Invalid));
    assert_eq!(local(11, 0), Err(Errno::Invalid));
    assert_eq!(accepting(CLOSE_ON_EXEC), Some(Accepting { close_on_exec: true, nonblocking: false }));
    assert_eq!(accepting(1), None);
    assert_eq!(message(0x4002), Some(Message { peek: true, nonblocking: false, quiet: true, whole: false, wait_all: false }));
    assert_eq!(message(1), None);
    assert_eq!(made(Asked { domain: 46, kind: STREAM, protocol: 0 }), Err(Errno::FamilyNotSupported));
    assert_eq!(made(Asked { domain: 2, kind: STREAM | NONBLOCK, protocol: 6 }), Ok(None));
    // AF_INET6 は、種類もプロトコルも見る前に無いと断る (`ipv6.disable=1` の Linux と同じ)。
    for (kind, protocol) in [(STREAM, 0), (DATAGRAM, 17), (3, 58), (4, 0), (STREAM, 999)] {
        assert_eq!(made(Asked { domain: 10, kind, protocol }), Err(Errno::FamilyNotSupported));
    }
    assert_eq!(made(Asked { domain: 10, kind: 11, protocol: 0 }), Err(Errno::Invalid));
}

#[test]
fn only_a_datagram_socket_forgets_its_peer() {
    assert_eq!(peer(Kind::Datagram, &[0, 0]), Ok(Peer::Nobody));
    assert_eq!(peer(Kind::Stream, &[0, 0, b'a']), Err(Errno::Invalid));
    assert_eq!(peer(Kind::Stream, &[1]), Err(Errno::Invalid));
    assert_eq!(peer(Kind::Packet, &[1, 0, b'a']), Ok(Peer::Named(Name::Path(b"a"))));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_name_ends_at_the_first_nul(rest in prop::collection::vec(any::<u8>(), 0..120)) {
        let address = [&[1, 0], rest.as_slice()].concat();
        let found = name(&address);
        match rest.first() {
            _ if rest.len() > 108 => prop_assert_eq!(found, Err(Errno::Invalid)),
            None => prop_assert_eq!(found, Err(Errno::Invalid)),
            Some(0) => prop_assert_eq!(found, Ok(Name::Abstract(&rest[1..]))),
            Some(_) => prop_assert_eq!(found, Ok(Name::Path(rest.split(|byte| *byte == 0).next().unwrap()))),
        }
    }
}

#[test]
fn the_family_alone_asks_for_any_name() {
    assert_eq!(binding(&[1, 0]), Ok(None));
    assert_eq!(binding(&[1, 0, b'a', 0]), Ok(Some(Name::Path(b"a"))));
    assert_eq!(binding(&[2, 0]), Err(Errno::Invalid));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_internet_address_reads_back(address: [u8; 4], port: u16, length in 0usize..16) {
        let written = internet_address((address, port));
        prop_assert_eq!(internet_binding(&written), Ok((address, port)));
        prop_assert_eq!(internet_peer(&written), Ok((address, port)));
        prop_assert_eq!(internet_destination(&written), Ok((address, port)));
        prop_assert!(!unspecified(&written));
        prop_assert_eq!(internet_binding(written.split_at(length).0), Err(Errno::Invalid));
    }

    #[test]
    fn an_internet_socket_is_decided_by_type_and_protocol(protocol in 0u32..300, kind in 0u32..12, privileged: bool) {
        let got = internet(Asked { domain: INTERNET, kind, protocol }, privileged);
        let wanted = match (kind, protocol) {
            (11.., _) | (_, 263..) => Err(Errno::Invalid),
            (1, 0 | 6) => Ok(Some(Made { kind: Kind::Stream, close_on_exec: false, nonblocking: false })),
            (2, 0 | 17) => Ok(Some(Made { kind: Kind::Datagram, close_on_exec: false, nonblocking: false })),
            (1, 262) => Ok(None),
            (2, 1) => Err(Errno::Access),
            (1 | 2, _) | (3, 0) => Err(Errno::ProtocolNotSupported),
            (3 | 10, _) if privileged => Ok(None),
            (3 | 10, _) => Err(Errno::NotPermitted),
            _ => Err(Errno::KindNotSupported),
        };
        prop_assert_eq!(got, wanted);
    }
}

proptest! {
    #[test]
    fn only_known_settings_are_read(name: u32, room: i32) {
        prop_assert_eq!(level(name), match name { 0 => Some(Level::Internet), 1 => Some(Level::Socket), 6 => Some(Level::Tcp), _ => None });
        prop_assert_eq!(setting(Level::Socket, name).is_some(), [2, 3, 4, 30, 38, 39].contains(&name));
        prop_assert_eq!(setting(Level::Internet, name), (name == 11).then_some(Setting::Reports));
        prop_assert_eq!(setting_length(Level::Socket, room, 1).ok(), (room >= 0).then(|| usize::try_from(room.min(4)).unwrap_or_default()));
        let short = (1..4).contains(&room);
        prop_assert_eq!(setting_length(Level::Internet, room, 1).ok(), (room >= 0).then(|| if short { 1 } else { usize::try_from(room.min(4)).unwrap_or_default() }));
        prop_assert_eq!(setting_length(Level::Internet, room, 256).ok(), setting_length(Level::Socket, room, 1).ok());
    }
}

proptest! {
    #[test]
    fn a_route_socket_is_decided_by_type_and_protocol(kind in 0u32..8, protocol in 0u32..40, cloexec: bool) {
        let flags = if cloexec { 0o2_000_000 } else { 0 };
        let got = route(Asked { domain: 16, kind: kind | flags, protocol });
        let expected = match (kind, protocol) {
            (2 | 3, 0) => Ok(Some((kind == 3, cloexec))),
            (2 | 3, 1..32) => Ok(None),
            (2 | 3, _) => Err(Errno::ProtocolNotSupported),
            _ => Err(Errno::KindNotSupported),
        };
        prop_assert_eq!(got.map(|made| made.map(|(raw, made)| (raw, made.close_on_exec))), expected);
        prop_assert_eq!(route(Asked { domain: 16, kind: 3 | 0x10_0000, protocol: 0 }), Err(Errno::Invalid));
    }
}

#[test]
fn the_descriptor_flag_comes_back() {
    assert_eq!(receiving(0x4000_0040), Receiving { flags: 0x40, returned: 0x4000_0000 });
    assert_eq!(receiving(2), Receiving { flags: 2, returned: 0 });
}

proptest! {
    #[test]
    fn a_peer_without_credentials_is_nobody(peer in proptest::option::of(any::<(u32, u32, u32)>())) {
        let record = peer_record(peer);
        let (process, user, group) = peer.unwrap_or((0, u32::MAX, u32::MAX));
        prop_assert_eq!(&record[..4], process.to_le_bytes());
        prop_assert_eq!(&record[4..8], user.to_le_bytes());
        prop_assert_eq!(&record[8..], group.to_le_bytes());
    }

    #[test]
    fn the_peer_record_is_cut_to_the_room(room in any::<i32>()) {
        match peer_length(room) {
            Ok(length) => prop_assert!(room >= 0 && length <= 12 && (length == 12 || Ok(length) == usize::try_from(room))),
            Err(error) => prop_assert!(room < 0 && error == Errno::Invalid),
        }
    }
}

proptest! {
    #[test]
    fn tcp_settings_accept_what_linux_accepts(name in 0_u32..12, given in prop_oneof![-3_i32..132, 32_760_i32..32_775, any::<i32>()]) {
        let known = TcpSetting::named(name);
        prop_assert_eq!(known.is_some(), [1, 4, 5, 6].contains(&name));
        prop_assert_eq!(setting(Level::Tcp, name), known.map(Setting::Tcp));
        if let Some(setting) = known {
            let most = if setting == TcpSetting::Probes { 127 } else { 32_767 };
            let expected = if setting == TcpSetting::NoDelay {
                Ok(u32::from(given != 0))
            } else if (1..=most).contains(&given) {
                Ok(given.unsigned_abs())
            } else {
                Err(Errno::Invalid)
            };
            prop_assert_eq!(setting.accepted(given), expected);
        }
    }
}

proptest! {
    #[test]
    fn a_socket_owns_three_levels(number in 0u32..64) {
        prop_assert_eq!(foreign_level(Kind::Stream, number), ![0, 1, 6].contains(&number));
        prop_assert_eq!(foreign_level(Kind::Datagram, number), ![0, 1, 17].contains(&number));
    }
}
