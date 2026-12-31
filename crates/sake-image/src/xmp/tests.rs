use proptest::prelude::*;

use super::{INVALID, read};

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
        let answer = read(&bytes(hex)).failure.unwrap_or(0);
        count = count.saturating_add(1);
        if answer != result {
            wrong.push(format!("{name}: {answer:08x} (Windows {result:08x})"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 100, "{count}");
}

/// 開けない中身の読みの順の記録。中身の 16 進と、全体を読むごとに位置だけを聞いた回数。
const READS: &str = include_str!("reads.txt");

#[test]
fn every_measured_refusal_reads_like_windows() {
    let mut wrong = Vec::new();
    let mut count = 0_u32;
    for line in READS.lines() {
        let (hex, expected) = line.split_once(' ').unwrap();
        let answer = read(&bytes(hex));
        let passes: String = answer.passes.iter().map(u8::to_string).collect();
        count = count.saturating_add(1);
        if passes != expected || answer.failure != Some(INVALID) {
            wrong.push(format!("{}: {passes} (Windows {expected})", String::from_utf8_lossy(&bytes(hex)).escape_debug()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 100, "{count}");
}

/// 開く中身と、根の形で断る中身の読みの順の記録。中身の 16 進、HRESULT、位置だけを聞いた回数。
const OPENS: &str = include_str!("opens.txt");

#[test]
fn every_measured_document_is_read_like_windows() {
    let mut wrong = Vec::new();
    let mut count = 0_u32;
    for line in OPENS.lines() {
        let mut fields = line.split(' ');
        let (hex, result, expected) = (fields.next().unwrap(), u32::from_str_radix(fields.next().unwrap(), 16).unwrap(), fields.next().unwrap());
        let answer = read(&bytes(hex));
        let passes: String = answer.passes.iter().map(u8::to_string).collect();
        count = count.saturating_add(1);
        if passes != expected || answer.failure.unwrap_or(0) != result {
            wrong.push(format!("{}: {passes} (Windows {expected})", String::from_utf8_lossy(&bytes(hex)).escape_debug()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 50, "{count}");
}

#[test]
fn long_and_deeply_nested_packets_are_answered() {
    let packet = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description>";
    let end = "</rdf:Description></rdf:RDF></x:xmpmeta>";
    let long = format!("{packet}{end}{}", " ".repeat(60000));
    assert_eq!(read(long.as_bytes()).failure, None);
    let deep = format!("{packet}{}{}{end}", "<rdf:li>".repeat(5000), "</rdf:li>".repeat(5000));
    assert_eq!(read(deep.as_bytes()).failure, None);
}

proptest! {
    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let answer = read(&bytes);
        prop_assert!(bytes.contains(&b'<') || answer.failure == Some(INVALID));
        prop_assert!(answer.passes.len() <= 5);
    }
}
