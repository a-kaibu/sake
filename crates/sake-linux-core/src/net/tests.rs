use proptest::prelude::*;

use super::*;

#[test]
fn each_socket_has_a_line() {
    let expected = [LOCAL, b"0000000000000000: 00000002 00000000 00000000 0005 01     7\n"].concat();
    assert_eq!(local(&[(Kind::Packet, 7)]), expected);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_line_ends_with_its_inode(inodes in prop::collection::vec(any::<u64>(), 0..20)) {
        let sockets: Vec<(Kind, u64)> = inodes.iter().map(|inode| (Kind::Stream, *inode)).collect();
        let text = String::from_utf8(local(&sockets)).unwrap();
        let shown: Vec<u64> = text.lines().skip(1).map(|line| line.split_whitespace().last().unwrap().parse().unwrap()).collect();
        prop_assert_eq!(shown, inodes);
    }
}
