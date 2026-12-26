use proptest::prelude::*;

use super::*;

fn asked(sequence: u32, family: u8, flags: u16) -> Vec<u8> {
    let mut bytes = 17u32.to_le_bytes().to_vec();
    bytes.extend_from_slice(&GET_ADDRESS.to_le_bytes());
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[family, 0, 0, 0]);
    bytes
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
    fn requests_are_read(sequence: u32, family: u8, dump: bool, junk in prop::collection::vec(any::<u8>(), 0..12)) {
        let flags = if dump { 0x301 } else { 1 };
        let mut bytes = [asked(sequence, family, flags), asked(sequence.wrapping_add(1), family, flags)].concat();
        let whole = Request { kind: GET_ADDRESS, sequence, family, dump };
        bytes.extend_from_slice(&junk);
        prop_assert_eq!(requests(&bytes), vec![whole, Request { sequence: sequence.wrapping_add(1), ..whole }]);
        prop_assert_eq!(requests(&junk), vec![]);
    }

    #[test]
    fn the_addresses_are_listed(address: [u8; 4], networked: bool, sequence: u32, port: u32) {
        let outside = networked.then_some(address);
        let listed = interfaces(outside);
        prop_assert_eq!(listed.iter().map(|interface| interface.name).collect::<Vec<_>>(), if networked { vec!["lo", "eth0"] } else { vec!["lo"] });
        let dump = address_dump(&listed, 0, Asking { sequence, port });
        prop_assert_eq!(dump.len(), 2);
        prop_assert_eq!(headers(&dump[0]), vec![(20, sequence, port); listed.len()]);
        prop_assert_eq!(headers(&dump[1]), vec![(3, sequence, port)]);
        // (IPv6 の一覧は空)
        prop_assert_eq!(address_dump(&listed, 10, Asking { sequence, port }), vec![dump[1].clone()]);
    }

    #[test]
    fn an_address_reads_back(port: u32, short in 0usize..ADDRESS_LENGTH) {
        prop_assert_eq!(parse_address(&address(port)), Ok((port, 0)));
        prop_assert_eq!(parse_address(&address(port)[..short]), Err(Errno::Invalid));
        prop_assert_eq!(parse_address(&[0; ADDRESS_LENGTH]), Err(Errno::Invalid));
    }
}
