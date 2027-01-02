//! 表の引き方を、一行ずつ数える引き方と比べ、並べた答えを番地をたどって読み返す。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{PROTOCOLS, Protocol, Record, SERVICES, Uses, encoded, protocol_named, protocol_numbered, service_at, service_named};

/// `at` から始まる並びを読む。
struct Block<'a> {
    at: u32,
    bytes: &'a [u8],
    width: Word,
}

impl Block<'_> {
    fn offset(&self, address: u64) -> usize {
        usize::try_from(address).unwrap().checked_sub(usize::try_from(self.at).unwrap()).unwrap()
    }

    fn size(&self) -> usize {
        match self.width {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    fn pointer(&self, offset: usize) -> u64 {
        let mut word = [0; 8];
        word.iter_mut().zip(self.bytes.iter().skip(offset).take(self.size())).for_each(|(to, from)| *to = *from);
        u64::from_le_bytes(word)
    }

    fn short(&self, offset: usize) -> u16 {
        u16::from_le_bytes([self.bytes[offset], self.bytes[offset.saturating_add(1)]])
    }

    fn text(&self, address: u64) -> Vec<u8> {
        self.bytes.iter().skip(self.offset(address)).copied().take_while(|&unit| unit != 0).collect()
    }

    /// NULL で終わる番地の列。
    fn list(&self, address: u64) -> Vec<u64> {
        (0..self.bytes.len()).map(|index| self.pointer(self.offset(address).saturating_add(index.saturating_mul(self.size())))).take_while(|&one| one != 0).collect()
    }

    fn texts(&self, address: u64) -> Vec<Vec<u8>> {
        self.list(address).into_iter().map(|one| self.text(one)).collect()
    }
}

fn name() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(1..=255u8, 0..20)
}

fn aliases() -> impl Strategy<Value = Vec<Vec<u8>>> {
    proptest::collection::vec(name(), 0..4)
}

fn record() -> impl Strategy<Value = Record> {
    let addresses = (1..17usize).prop_flat_map(|length| proptest::collection::vec(proptest::collection::vec(any::<u8>(), length), 1..5));
    prop_oneof![
        (name(), aliases(), any::<u16>(), addresses).prop_map(|(name, aliases, family, addresses)| Record::Host { name, aliases, family, addresses }),
        (name(), aliases(), any::<u16>(), name()).prop_map(|(name, aliases, port, protocol)| Record::Service { name, aliases, port, protocol }),
        (name(), aliases(), any::<u16>()).prop_map(|(name, aliases, number)| Record::Protocol { name, aliases, number }),
    ]
}

fn asked() -> impl Strategy<Value = Option<Vec<u8>>> {
    prop_oneof![Just(None), Just(Some(Vec::new())), "(?i)tcp|udp|sctp".prop_map(|text| Some(text.into_bytes()))]
}

proptest! {
    /// 番地をたどると元の答えになる。
    #[test]
    fn the_block_reads_back(record in record(), at in 1..0x4000_0000u32, wide in any::<bool>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let bytes = encoded(&record, at, width).unwrap();
        let block = Block { at, bytes: &bytes, width };
        let size = block.size();
        let text = block.text(block.pointer(0));
        let others = block.texts(block.pointer(size));
        let third = size.saturating_mul(2);
        match record {
            Record::Host { name, aliases, family, addresses } => {
                prop_assert_eq!((text, others), (name, aliases));
                let length = usize::from(block.short(third.saturating_add(2)));
                prop_assert_eq!(block.short(third), family);
                let list = block.list(block.pointer(third.saturating_add(4).next_multiple_of(size)));
                let read: Vec<Vec<u8>> = list.into_iter().map(|one| bytes.iter().skip(block.offset(one)).take(length).copied().collect()).collect();
                prop_assert_eq!(read, addresses);
            }
            Record::Service { name, aliases, port, protocol } => {
                prop_assert_eq!((text, others), (name, aliases));
                let (port_at, protocol_at) = if wide { (24, 16) } else { (8, 12) };
                prop_assert_eq!(block.short(port_at), port.swap_bytes());
                prop_assert_eq!(block.text(block.pointer(protocol_at)), protocol);
            }
            Record::Protocol { name, aliases, number } => {
                prop_assert_eq!((text, others), (name, aliases));
                prop_assert_eq!(block.short(third), number);
            }
        }
    }

    /// どの名前と別名でも、大文字にしても、その名前を持つ行に当たる。
    #[test]
    fn a_service_is_found_by_any_of_its_names(line in 0..SERVICES.len(), which in any::<prop::sample::Index>(), asked in asked(), upper in any::<bool>()) {
        let (names, _, _) = SERVICES[line];
        let mut name = names[which.index(names.len())].as_bytes().to_vec();
        if upper {
            name.make_ascii_uppercase();
        }
        let mut expected = None;
        for &(others, port, uses) in SERVICES {
            if expected.is_none() && others.iter().any(|other| other.as_bytes().eq_ignore_ascii_case(&name)) {
                expected = uses.answers(asked.as_deref()).map(|protocol| (others, port, protocol));
            }
        }
        prop_assert_eq!(service_named(&name, asked.as_deref()).map(|found| (found.names, found.port, found.protocol)), expected);
    }

    /// port は、手順の合う初めの行。指定の無い手順は、その行の先の手順。
    #[test]
    fn a_port_answers_its_first_line(port in prop_oneof![any::<u16>(), (0..SERVICES.len()).prop_map(|line| SERVICES[line].1)], asked in asked()) {
        let found = service_at(port, asked.as_deref());
        let first = SERVICES.iter().find(|(_, at, uses)| *at == port && uses.answers(asked.as_deref()).is_some());
        prop_assert_eq!(found.map(|found| found.names), first.map(|line| line.0));
        if let (Some(found), Some(&(_, _, uses))) = (found, first) {
            let wanted = asked.as_deref().filter(|text| !text.is_empty());
            let expected = match wanted {
                Some(text) => if text.eq_ignore_ascii_case(b"tcp") { Protocol::Tcp } else { Protocol::Udp },
                None => if matches!(uses, Uses::Udp | Uses::UdpFirst) { Protocol::Udp } else { Protocol::Tcp },
            };
            prop_assert_eq!(found.protocol, expected);
            prop_assert_eq!(found.protocol.name().len(), 3);
        }
    }

    /// 手順の番号は、名前でも番号でも同じ行に当たる。表に無い番号は 32 ビットの全てで無い。
    #[test]
    fn a_protocol_is_found_both_ways(line in 0..PROTOCOLS.len(), other in any::<u32>()) {
        let (names, number) = PROTOCOLS[line];
        for name in names {
            prop_assert_eq!(protocol_named(name.to_ascii_lowercase().as_bytes()).map(|found| found.1), Some(number));
        }
        prop_assert_eq!(protocol_numbered(number.into()), Some((names, number)));
        prop_assert_eq!(protocol_numbered(other).is_some(), PROTOCOLS.iter().any(|line| u32::from(line.1) == other));
    }
}
