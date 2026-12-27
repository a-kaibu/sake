use proptest::prelude::*;

use super::*;

fn asked(kind: u16, sequence: u32, family: u8, flags: u16) -> Vec<u8> {
    let mut bytes = 17u32.to_le_bytes().to_vec();
    bytes.extend_from_slice(&kind.to_le_bytes());
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[family, 0, 0, 0]);
    bytes
}

/// 問い合わせ一つを読んで、返しの伝文の束を取り出す。
fn told(bytes: &[u8], outside: Option<[u8; 4]>, port: u32) -> Vec<Vec<u8>> {
    let Reply::Told(told) = reply(&requests(bytes)[0], &interfaces(outside), port, false) else { panic!("返しが無い") };
    told
}

/// 答えの伝文ごとの種類と番号の組。
fn headers(datagram: &[u8]) -> Vec<(u16, u32, u32)> {
    let mut found = Vec::new();
    let mut rest = datagram;
    while let Some((header, _)) = rest.split_first_chunk::<16>() {
        let word = |at: usize| u32::from_le_bytes(*header[at..].first_chunk().unwrap());
        found.push((u16::from_le_bytes([header[4], header[5]]), word(8), word(12)));
        rest = &rest[usize::try_from(word(0)).unwrap().next_multiple_of(4)..];
    }
    found
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn requests_are_read(sequence: u32, family: u8, flags: u16, junk in prop::collection::vec(any::<u8>(), 0..12)) {
        let first = asked(GET_ADDRESS, sequence, family, flags);
        let second = asked(GET_LINK, sequence.wrapping_add(1), family, flags);
        // (17 バイトの伝文は、20 バイトの境まで埋めてある)
        let mut bytes = [first.clone(), second.clone()].concat();
        bytes.extend_from_slice(&junk);
        prop_assert_eq!(requests(&bytes), vec![Request { kind: GET_ADDRESS, flags, sequence, whole: &first[..17] }, Request { kind: GET_LINK, flags, sequence: sequence.wrapping_add(1), whole: &second[..17] }]);
        prop_assert_eq!(requests(&junk), vec![]);
    }

    #[test]
    fn the_addresses_are_listed(address: [u8; 4], networked: bool, sequence: u32, port: u32) {
        let outside = networked.then_some(address);
        let listed = interfaces(outside);
        prop_assert_eq!(listed.iter().map(|interface| interface.name).collect::<Vec<_>>(), if networked { vec!["lo", "eth0"] } else { vec!["lo"] });
        let count = listed.len();
        for (kind, answer, messages) in [(GET_ADDRESS, 20, count), (GET_LINK, 16, count), (GET_ROUTE, 24, count.saturating_add(2)), (GET_RULE, 32, 3)] {
            let dump = told(&asked(kind, sequence, 0, 0x301), outside, port);
            prop_assert_eq!(dump.len(), 2);
            prop_assert_eq!(headers(&dump[0]), vec![(answer, sequence, port); messages]);
            prop_assert_eq!(headers(&dump[1]), vec![(3, sequence, port)]);
            // (IPv6 の番地・経路・規則は一つも無く、口の一覧はどの家族でも同じ)
            let six = told(&asked(kind, sequence, 10, 0x301), outside, port);
            prop_assert_eq!(six, if kind == GET_LINK { dump } else { vec![dump[1].clone()] });
        }
        let neighbours = told(&asked(GET_NEIGHBOUR, sequence, 0, 0x301), outside, port);
        prop_assert_eq!(headers(&neighbours[0]), vec![(3, sequence, port)]);
    }

    #[test]
    fn changes_are_refused(kind in 0u16..124, flags: u16, sequence: u32, port: u32) {
        let bytes = asked(kind, sequence, 0, flags);
        let request = requests(&bytes)[0];
        let reply = reply(&request, &interfaces(None), port, false);
        if flags & 1 == 0 || kind < 16 {
            let expected = usize::from(flags & 4 != 0);
            prop_assert!(matches!(&reply, Reply::Told(told) if told.len() == expected));
        } else if kind & 3 != 2 {
            let Reply::Told(told) = reply else { return Err(TestCaseError::fail("断っていない")) };
            prop_assert_eq!(headers(&told[0]), vec![(2, sequence, port)]);
            prop_assert_eq!(&told[0][16..20], &(-1i32).to_le_bytes());
            prop_assert_eq!(&told[0][20..37], &bytes[..17]);
        }
    }

    #[test]
    fn an_address_reads_back(port: u32, short in 0usize..ADDRESS_LENGTH) {
        prop_assert_eq!(parse_address(&address(port)), Ok((port, 0)));
        prop_assert_eq!(parse_address(&address(port)[..short]), Err(Errno::Invalid));
        prop_assert_eq!(parse_address(&[0; ADDRESS_LENGTH]), Err(Errno::Invalid));
    }
}
