use super::{Fetched, Fetching};
use crate::incoming::{Answer, Ask};
use proptest::prelude::*;

/// `len` バイトずつの中身の画素の塊を並べたファイル。最初の塊は 33 から始まる。
fn file(lengths: &[usize]) -> Vec<u8> {
    let mut data = vec![0; 33];
    for (k, &len) in lengths.iter().enumerate() {
        data.extend_from_slice(&u32::try_from(len).unwrap().to_be_bytes());
        data.extend_from_slice(b"IDAT");
        data.extend((0..len).map(|at| u8::try_from(at.wrapping_add(k) % 251).unwrap()));
        data.extend_from_slice(&[0; 4]);
    }
    data.extend_from_slice(b"\0\0\0\0IEND\0\0\0\0");
    data
}

/// 全て読み足すまで回して、呼び順の記録と読んだ画素を返す。`fail` 番目 (1 から) の呼び出しは失敗し、`short` 番目は 1 バイト短い。
fn run(data: &[u8], fail: u32, short: u32) -> (String, Fetched, Vec<u8>) {
    let first = u32::from_be_bytes(data[33..37].try_into().unwrap());
    let (mut fetching, mut ask) = Fetching::new(33, first);
    let (mut log, mut at, mut calls) = (Vec::new(), 0_usize, 0_u32);
    loop {
        calls = calls.saturating_add(1);
        let mut answer = Answer::default();
        match ask {
            Ask::Go { at: to } => {
                at = usize::try_from(to).unwrap();
                log.push(format!("s0:{to}"));
            }
            Ask::Read { len } => {
                let end = data.len().min(at.saturating_add(usize::try_from(len).unwrap()));
                answer.bytes = data[at.min(end)..end].to_vec();
                if calls == short {
                    answer.bytes.pop();
                }
                at = end;
                log.push(format!("r{len}"));
            }
            other @ (Ask::Query { .. } | Ask::AddRef | Ask::Release | Ask::Here | Ask::Back { .. } | Ask::Stat) => panic!("{other:?}"),
        }
        if calls == fail {
            answer.result = 0x8004_1234;
        }
        match fetching.step(&answer) {
            Fetched::Ask(next) => ask = next,
            Fetched::Grown => ask = fetching.more(),
            done @ (Fetched::Ended | Fetched::Failed { .. } | Fetched::Unmeasured) => return (log.join(" "), done, fetching.pixels().to_vec()),
        }
    }
}

fn body(data: &[u8]) -> Vec<u8> {
    let mut rest = &data[33..];
    let mut pixels = Vec::new();
    while let Some((header, after)) = rest.split_first_chunk::<8>() {
        let [a, b, c, d, e, f, g, h] = *header;
        if [e, f, g, h] != *b"IDAT" {
            break;
        }
        let len = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap();
        pixels.extend_from_slice(&after[..len]);
        rest = &after[len.saturating_add(4)..];
    }
    pixels
}

#[test]
fn one_chunk_is_read_in_portions() {
    // 測定の「one」(中身 27359 バイト) の呼び順。
    let data = file(&[27359]);
    let (log, end, pixels) = run(&data, 0, 0);
    let pieces = "s0:33 r8 s0:33 r5120 s0:5153 r5120 s0:10273 r5120 s0:15393 r5120 s0:20513 r5120 s0:25633 r1767";
    assert_eq!(log, format!("{pieces} s0:33 r8 s0:27404 r8"));
    assert_eq!(end, Fetched::Ended);
    assert_eq!(pixels, body(&data));
    // 短い塊は、最初の塊だけ次の塊の見出しまで読む。
    assert_eq!(run(&file(&[25, 25]), 0, 0).0, "s0:33 r8 s0:33 r45 s0:33 r8 s0:70 r8 s0:70 r37 s0:70 r8 s0:107 r8");
    // 切れ端の切れ目で中身が終われば、残りだけを読む。
    assert!(run(&file(&[5116]), 0, 0).0.starts_with("s0:33 r8 s0:33 r5120 s0:5153 r4 "));
}

#[test]
fn later_chunks_reread_the_previous_header() {
    let data = file(&[7000, 7000]);
    let (log, _, pixels) = run(&data, 0, 0);
    assert!(log.starts_with("s0:33 r8 s0:33 r5120 s0:5153 r1888 s0:33 r8 s0:7045 r8 s0:7045 r5120 s0:12165 r1888"), "{log}");
    assert_eq!(pixels, body(&data));
}

#[test]
fn failures_tell_whether_pixels_came() {
    let data = file(&[7000]);
    for fail in 1..=4 {
        assert_eq!(run(&data, fail, 0).1, Fetched::Failed { result: 0x8004_1234, first: true }, "{fail}");
    }
    assert_eq!(run(&data, 5, 0).1, Fetched::Failed { result: 0x8004_1234, first: false });
    assert_eq!(run(&data, 0, 2).1, Fetched::Unmeasured);
    assert_eq!(run(&data, 0, 4).1, Fetched::Unmeasured);
}

proptest! {
    #[test]
    fn every_chunk_list_is_read_whole(lengths in proptest::collection::vec(1usize..12_000, 1..4)) {
        let data = file(&lengths);
        let (_, end, pixels) = run(&data, 0, 0);
        prop_assert_eq!(end, Fetched::Ended);
        prop_assert_eq!(pixels, body(&data));
    }
}
