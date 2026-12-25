//! 計算の試験 (crates/sake-image) と部品の表 (crates/sake-windowscodecs/build/wic.rs) が読む、Windows 実機の測定 (guest/wicorder.golden と
//! guest/wiccomponents.golden) の形を確かめる。

use sake_testkit::{WICCOMPONENTS_GOLDEN, WICORDER_GOLDEN};

/// golden の行。UTF-8 でなければ `None`。
fn lines(golden: &[u8]) -> Option<Vec<&str>> {
    Some(std::str::from_utf8(golden).ok()?.lines().collect())
}

/// 大きさの変換は、縮める源の有無・補間・大きさの全ての組にあり、それぞれ 22 回の写しの行が続く。
#[test]
fn every_scaler_is_copied_as_often() {
    let mut scalers = std::collections::BTreeSet::new();
    let mut copies = Vec::new();
    for line in lines(WICORDER_GOLDEN).expect("ASCII") {
        if let Some(head) = line.strip_prefix("scaler ") {
            assert!(scalers.insert(head), "{head} が二度ある");
            copies.push(0);
        } else {
            assert!(line.starts_with(' ') && line.contains(": "), "写しの行でない: {line}");
            *copies.last_mut().expect("大きさの変換の行が先") += 1;
        }
    }
    let (able, modes): (Vec<_>, Vec<_>) = scalers.iter().map(|head| head.split_once(' ').expect("源と補間")).unzip();
    assert_eq!((able.iter().filter(|able| **able == "1").count(), modes.len()), (90, 180));
    assert_eq!(copies, [22; 180]);
}

/// 部品の種類ごとの列挙は 32 までの種類で成功して 64 と 128 では E_INVALIDARG になり、部品の行には CLSID と、それを答える CreateComponentInfo の答えが続く。
#[test]
fn every_component_is_listed_with_its_answer() {
    let listed = lines(WICCOMPONENTS_GOLDEN).expect("ASCII");
    let (mut kinds, mut components, mut schemas) = (Vec::new(), 0, 0);
    for (at, line) in listed.iter().enumerate() {
        let next = listed.get(at + 1).copied().unwrap_or("");
        if let Some(kind) = line.strip_prefix("types=0x") {
            kinds.push(u32::from_str_radix(kind, 16).expect("部品の種類"));
            assert!(next.starts_with("  options="), "{line} の次: {next}");
        } else if let Some(id) = line.strip_prefix("  clsid=") {
            assert!(id.len() == 32 && next == "    info=0x00000000", "{line} の次: {next}");
            components += 1;
        } else if line.starts_with("schema ") {
            assert!(next.starts_with("  name=0x"), "{line} の次: {next}");
            schemas += 1;
        } else if let Some((name, answer)) = line.split_once("enumerator=") {
            let known = kinds.last().is_some_and(|kind| *kind < 64);
            assert!(name == "  " && answer.starts_with(if known { "0x00000000" } else { "0x80070057" }), "{line}");
        }
    }
    assert_eq!(kinds, [1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 32, 32, 64, 64, 128, 128]);
    assert_eq!((components, schemas), (410, 27));
}
