use proptest::prelude::*;

use super::{INVALID, fault};

/// 実機で測った中身 (16 進、空は `-`) と、デコーダーを作る答え。
const MEASURED: &str = include_str!("windows.txt");

/// 16 進の並び。
fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes().as_chunks::<2>().0.iter().map(|pair| u8::from_str_radix(core::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

#[test]
fn every_measured_packet_answers_like_windows() {
    let mut wrong = Vec::new();
    let mut count = 0_u32;
    for line in MEASURED.lines() {
        let mut fields = line.split(' ');
        let (name, hex, result) = (fields.next().unwrap(), fields.next().unwrap(), u32::from_str_radix(fields.next().unwrap(), 16).unwrap());
        let answer = fault(&bytes(hex)).map_or(0, |fault| fault.failure);
        count = count.saturating_add(1);
        if answer != result {
            wrong.push(format!("{name}: {answer:08x} (Windows {result:08x})"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 100, "{count}");
}

#[test]
fn long_and_deeply_nested_packets_are_answered() {
    let packet = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description>";
    let end = "</rdf:Description></rdf:RDF></x:xmpmeta>";
    let long = format!("{packet}{end}{}", " ".repeat(60000));
    assert_eq!(fault(long.as_bytes()), None);
    let deep = format!("{packet}{}{}{end}", "<rdf:li>".repeat(5000), "</rdf:li>".repeat(5000));
    assert_eq!(fault(deep.as_bytes()), None);
}

proptest! {
    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let answer = fault(&bytes);
        prop_assert!(answer.is_some() || bytes.contains(&b'<'));
        let refused_as_invalid = answer.is_some_and(|fault| fault.failure == INVALID);
        prop_assert!(bytes.contains(&b'<') || refused_as_invalid);
    }
}
