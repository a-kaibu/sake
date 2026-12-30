//! 引き方の性質。実機の答えとの一致は guest/winaddr.golden が確かめる。

use sake_winapi::word::Word;
use proptest::prelude::*;

use super::services::SERVICES;
use super::{Address, Entry, Failure, Found, INET, INET6, Place, Question, Shape, Stop, Uses, encoded, resolve};

fn asked<'a>(node: Option<&'a [u8]>, service: Option<&'a [u8]>, family: u32) -> Question<'a> {
    Question { node, service, hints: [0, family, 0, 0, 0, 0, 0, 0] }
}

/// services ファイルの全ての名前は、大文字で問うても最初の行の port を返し、TCP だけの口は UDP の問いには無い。
#[test]
fn every_service_name_answers_its_first_port() {
    for &(names, _, uses) in SERVICES {
        for name in names {
            let first = SERVICES.iter().find(|(others, ..)| others.iter().any(|other| other.eq_ignore_ascii_case(name))).map(|&(_, port, _)| port);
            let upper = name.to_ascii_uppercase();
            let answer = resolve(asked(Some(b"10.1.2.3"), Some(upper.as_bytes()), 0), b"SAKE").unwrap();
            assert_eq!(answer.first().map(|entry| entry.port), first, "{name}");
            let udp = resolve(Question { node: Some(b"10.1.2.3"), service: Some(name.as_bytes()), hints: [0, 0, 2, 0, 0, 0, 0, 0] }, b"SAKE");
            assert_eq!(udp.is_err(), uses == Uses::Tcp, "{name}");
        }
    }
}

proptest! {
    /// 引いた番地は、同じものを除いて順のまま答えになり、正しい名前は終わりの点を落として先頭だけに付く。AF_INET6 は
    /// 番地を返さず、AAAA の有無で断り方が変わる。
    #[test]
    fn looked_up_addresses_become_entries(four in proptest::collection::vec(proptest::array::uniform4(0u8..2), 0..6), six: bool, name in proptest::option::of("[A-Za-z]{1,5}"), dot: bool, port: u16, family in prop_oneof![Just(0u32), Just(INET), Just(INET6)], canonical: bool) {
        let shape = Shape { port, socktype: 1, protocol: 6, family, canonical };
        let spelled = name.as_ref().map(|name| if dot { format!("{name}.").into_bytes() } else { name.clone().into_bytes() });
        let found = Found { four: four.clone(), six, canonical: spelled };
        let mut kept: Vec<[u8; 4]> = Vec::new();
        for address in &four {
            if !kept.contains(address) {
                kept.push(*address);
            }
        }
        match shape.answered(&found) {
            Ok(entries) => {
                prop_assert_ne!(family, INET6);
                let got: Vec<Address> = entries.iter().map(|entry| entry.address).collect();
                prop_assert_eq!(got, kept.iter().map(|&address| Address::V4(address)).collect::<Vec<_>>());
                prop_assert!(entries.iter().all(|entry| entry.port == port && entry.flags == 0));
                let mut names = entries.into_iter().map(|entry| entry.canonical);
                prop_assert_eq!(names.next().flatten(), name.filter(|_| canonical).map(String::into_bytes));
                prop_assert!(names.all(|name| name.is_none()));
            }
            Err(Failure::NoData) => prop_assert!(family == INET6 && six),
            Err(failure) => {
                prop_assert_eq!(failure, Failure::NotFound);
                let nothing = if family == INET6 { !six } else { kept.is_empty() };
                prop_assert!(nothing);
            }
        }
    }

    /// 64 ビットのブロックは、長さと三つの番地が 8 バイト。
    #[test]
    fn wide_blocks_hold_eight_byte_fields(octets: [u8; 4], port: u16, at in 1u32..0x7000_0000, next: u32) {
        let entry = Entry { flags: 4, socktype: 1, protocol: 6, address: Address::V4(octets), port, canonical: None };
        let block = encoded(&entry, Place { at, next }, Word::Wide).unwrap();
        let (fields, _) = block.get(16..48).unwrap().as_chunks::<8>();
        let fields: Vec<u64> = fields.iter().map(|field| u64::from_le_bytes(*field)).collect();
        prop_assert_eq!(fields, vec![16, 0, u64::from(at.wrapping_add(48)), u64::from(next)]);
        prop_assert_eq!(block.len(), 64);
    }

    /// ブロックの語は、置き場所と番地と名前を指す。
    #[test]
    fn blocks_point_into_themselves(octets: [u8; 4], port: u16, at in 1u32..0x7000_0000, next: u32, name in proptest::option::of("[a-z.]{0,12}")) {
        let entry = Entry { flags: 4, socktype: 1, protocol: 6, address: Address::V4(octets), port, canonical: name.clone().map(String::into_bytes) };
        let block = encoded(&entry, Place { at, next }, Word::Narrow).unwrap();
        let (words, _) = block.as_chunks::<4>();
        let words: Vec<u32> = words.iter().take(8).map(|word| u32::from_le_bytes(*word)).collect();
        let pointed = name.as_ref().map_or(0, |_| at.wrapping_add(48));
        prop_assert_eq!(words, vec![4, 2, 1, 6, 16, pointed, at.wrapping_add(32), next]);
        prop_assert_eq!(block.len(), name.map_or(48, |name| name.len().wrapping_add(49)));
        let spot: Vec<u8> = [port.to_be_bytes().as_slice(), &octets].concat();
        prop_assert_eq!(block.get(34..40), Some(spot.as_slice()));
    }

    /// 十進の番地と十進の port は、そのまま読める。
    #[test]
    fn numbers_read_back(octets: [u8; 4], port: u16) {
        let [a, b, c, d] = octets;
        let node = format!("{a}.{b}.{c}.{d}");
        let service = port.to_string();
        let answer = resolve(asked(Some(node.as_bytes()), Some(service.as_bytes()), 0), b"SAKE").unwrap();
        prop_assert_eq!(answer.len(), 1);
        let got = answer.first().map(|entry| (entry.address, entry.port));
        prop_assert_eq!(got, Some((Address::V4(octets), port)));
    }

    /// どんな問いの答えも、問うた家族の番地だけで、断るときは答えが無い。
    #[test]
    fn answers_fit_the_asked_family(node in proptest::option::of("[a-z0-9:. \\[\\]%x-]{0,24}|localhost|::1|10\\.0\\.0\\.1"), service in proptest::option::of("[a-z0-9+ -]{0,12}|http|domain"), hints in proptest::array::uniform4(prop_oneof![0u32..5, Just(6), Just(23)])) {
        let [flags, family, socktype, protocol] = hints;
        let question = Question { node: node.as_deref().map(str::as_bytes), service: service.as_deref().map(str::as_bytes), hints: [flags, family, socktype, protocol, 0, 0, 0, 0] };
        match resolve(question, b"SAKE") {
            Ok(entries) => {
                prop_assert!(!entries.is_empty());
                for entry in entries {
                    let kind = match entry.address {
                        Address::V4(_) => INET,
                        Address::V6 { .. } => INET6,
                    };
                    prop_assert!(family == 0 || family == kind);
                    prop_assert_eq!(entry.protocol, protocol);
                }
            }
            Err(Stop::Failed(Failure::Family)) => prop_assert!(!matches!(family, 0 | 2 | 23)),
            Err(Stop::Failed(Failure::SocketType)) => prop_assert!(socktype > 3),
            Err(Stop::Elsewhere(asked)) => prop_assert_eq!((asked.shape.family, asked.shape.protocol), (family, protocol)),
            Err(Stop::Failed(Failure::Hints | Failure::Service | Failure::NotFound | Failure::Invalid | Failure::NoData) | Stop::Unmeasured(_)) => {}
        }
    }
}
