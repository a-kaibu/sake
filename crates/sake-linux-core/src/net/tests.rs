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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_line_ends_with_its_inode(inodes in prop::collection::vec(any::<u64>(), 0..20)) {
        let sockets: Vec<Row<'_>> = inodes.iter().map(|inode| Row { kind: Kind::Stream, inode: *inode, link: Link::Alone, listening: false, name: b"" }).collect();
        let text = String::from_utf8(local(&sockets)).unwrap();
        let shown: Vec<u64> = text.lines().skip(1).map(|line| line.split_whitespace().last().unwrap().parse().unwrap()).collect();
        prop_assert_eq!(shown, inodes);
    }
}
