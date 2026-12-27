use proptest::prelude::*;

use super::*;

#[test]
fn each_socket_has_a_line() {
    let expected = [LOCAL, b"0000000000000000: 00000002 00000000 00000000 0005 01     7\n"].concat();
    assert_eq!(local(&[Row { kind: Kind::Packet, inode: 7, link: Link::Alone, listening: false, name: b"" }]), expected);
    let states = String::from_utf8(local(&[Row { kind: Kind::Stream, inode: 8, link: Link::Joined, listening: false, name: b"/a\0" }, Row { kind: Kind::Stream, inode: 9, link: Link::Cut, listening: false, name: b"\0a\0b" }])).unwrap();
    let lines: Vec<&str> = states.lines().skip(1).collect();
    assert_eq!(lines, ["0000000000000000: 00000003 00000000 00000000 0001 03     8 /a", "0000000000000000: 00000002 00000000 00000000 0001 03     9 @a@b"]);
}

#[test]
fn each_connection_has_a_line() {
    let loopback = |port| Endpoint { address: [127, 0, 0, 1], port };
    let row = InternetRow { local: loopback(0xb621), remote: Endpoint::default(), state: InternetState::Closed, received: 0x340, user: 65534, inode: 201_923, dropped: 0, remaining: 0 };
    let text = String::from_utf8(udp(&[row])).unwrap();
    assert_eq!(text.lines().nth(1).unwrap().trim_end(), "    0: 0100007F:B621 00000000:0000 07 00000000:00000340 00:00000000 00000000 65534        0 201923 2 0000000000000000 0");
    let waiting = InternetRow { remote: loopback(80), state: InternetState::TimeWait, received: 0, inode: 0, user: 0, remaining: 47, ..row };
    let text = String::from_utf8(tcp(&[waiting])).unwrap();
    assert_eq!(text.lines().nth(1).unwrap().trim_end(), "   0: 0100007F:B621 0100007F:0050 06 00000000:00000000 03:0000125C 00000000     0        0 0 3 0000000000000000");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_line_ends_with_its_inode(inodes in prop::collection::vec(any::<u64>(), 0..20)) {
        let sockets: Vec<Row<'_>> = inodes.iter().map(|inode| Row { kind: Kind::Stream, inode: *inode, link: Link::Alone, listening: false, name: b"" }).collect();
        let text = String::from_utf8(local(&sockets)).unwrap();
        let shown: Vec<u64> = text.lines().skip(1).map(|line| line.split_whitespace().last().unwrap().parse().unwrap()).collect();
        prop_assert_eq!(shown, inodes);
    }

    #[test]
    fn internet_tables_have_a_line_of_fixed_width_for_each_socket(ports in prop::collection::vec(any::<u16>(), 0..20), remaining in 0u64..61) {
        let rows: Vec<InternetRow> = ports.iter().map(|&port| InternetRow { local: Endpoint { address: [127, 0, 0, 1], port }, remote: Endpoint::default(), state: InternetState::Listening, received: 0, user: 0, inode: 1, dropped: 0, remaining }).collect();
        for (table, width) in [(tcp(&rows), 149), (udp(&rows), 127)] {
            let text = String::from_utf8(table).unwrap();
            let widths: Vec<usize> = text.lines().skip(1).map(str::len).collect();
            prop_assert_eq!(widths, vec![width; ports.len()]);
        }
    }
}

proptest! {
    #[test]
    fn every_interface_has_a_line(names in prop::collection::vec("[a-z0-9]{1,6}", 0..4)) {
        let told = devices(names.iter().map(String::as_str));
        let text = String::from_utf8(told).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        prop_assert_eq!(lines.len(), names.len().saturating_add(2));
        for (line, name) in lines.iter().skip(2).zip(&names) {
            prop_assert_eq!(line.split_once(':').map(|(label, _)| label.trim()), Some(name.as_str()));
            prop_assert_eq!(line.split_once(':').map(|(_, counters)| counters.split_whitespace().count()), Some(16));
        }
    }
}
