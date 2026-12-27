use super::rest;
use crate::incoming::fake::Fake;
use crate::incoming::{Ask, Next, Opening, UNKNOWN_FORMAT};
use proptest::prelude::*;

/// 見出しの長さ `len`、1 画素 `bits` ビット、圧縮 `compression`、色の数 `used`、画素の始まり `pixels` の BMP の頭。
fn head(len: u32, bits: u16, compression: u32, used: u32, pixels: u32) -> Vec<u8> {
    let mut bytes = vec![0; 14_usize.saturating_add(usize::try_from(len).unwrap())];
    bytes[..2].copy_from_slice(b"BM");
    bytes[10..14].copy_from_slice(&pixels.to_le_bytes());
    bytes[14..18].copy_from_slice(&len.to_le_bytes());
    let at: usize = if len == 12 { 24 } else { 28 };
    bytes[at..at.saturating_add(2)].copy_from_slice(&bits.to_le_bytes());
    if len != 12 {
        bytes[30..34].copy_from_slice(&compression.to_le_bytes());
        bytes[46..50].copy_from_slice(&used.to_le_bytes());
    }
    bytes
}

/// BMP の頭 `data` を読み、始まりの戻しより後の呼び順と結果を返す。`fail` 番目 (1 から) の呼び出しは失敗し、ほかの QueryInterface は
/// 答えない。
fn open(data: &[u8], fail: u32) -> (String, Next) {
    let (mut opening, mut ask) = Opening::new(24);
    let mut stream = Fake::new(data);
    let mut calls = 0_u32;
    loop {
        let mut answer = match ask {
            Ask::Query { .. } | Ask::AddRef | Ask::Release => crate::incoming::Answer { result: 0x8000_4002, ..Default::default() },
            Ask::Stat => crate::incoming::Answer { value: 1000, ..Default::default() },
            Ask::Here | Ask::Back { .. } | Ask::Go { .. } | Ask::Read { .. } => stream.answer(&ask),
        };
        if !matches!(ask, Ask::Query { .. } | Ask::AddRef) {
            calls = calls.saturating_add(1);
            if calls == fail {
                answer.result = 0x8004_1234;
            }
        }
        match opening.step(&answer) {
            Next::Ask(next) => ask = next,
            done @ (Next::Opened(_) | Next::Bitmap(_) | Next::Jpeg(_) | Next::Gif { .. } | Next::Animated { .. } | Next::Refused(_) | Next::Accepted | Next::Unmeasured) => {
                let trace = stream.trace();
                let from = trace.find("s0:0 ").unwrap_or(0);
                return (trace[from..].to_owned(), done);
            }
        }
    }
}

#[test]
fn a_bitmap_is_read_in_the_order_of_windows() {
    let mut data = head(40, 8, 0, 8, 86);
    data.extend_from_slice(&[9; 64]);
    let (trace, done) = open(&data, 0);
    assert_eq!(trace, "s0:0 r14 r4 r36 r32");
    let Next::Bitmap(found) = done else { panic!("{done:?}") };
    assert_eq!((found.base, found.size, found.bytes.len()), (0, 1000, 86));
}

#[test]
fn failures_and_short_reads_follow_windows() {
    let data = head(40, 24, 0, 0, 54);
    let run = |data: &[u8], fail| open(data, fail).1;
    // 位置、名乗り、読み手の戻し 15 回、位置、戻し、位置の後が、先頭への移動。
    for (fail, result) in [(3, crate::incoming::NO_COMPONENT), (21, 0x8004_1234), (22, UNKNOWN_FORMAT), (23, 0x8004_1234)] {
        assert_eq!(run(&data, fail), Next::Refused(result), "{fail}");
    }
    assert_eq!(run(&data[..40], 0), Next::Refused(0x8898_2f72));
}

#[test]
fn the_palette_size_follows_the_header() {
    for ((len, bits, compression, used, pixels), expected) in [
        ((40, 8, 0, 8, 86), Some(32)),
        ((40, 4, 0, 0, 118), Some(64)),
        ((12, 8, 0, 0, 794), Some(768)),
        ((40, 24, 0, 0, 64), Some(0)),
        ((40, 32, 3, 0, 66), Some(12)),
        ((124, 32, 3, 0, 138), Some(0)),
        ((40, 8, 1, 0, 1078), None),
        ((40, 24, 0, 2, 62), None),
        ((40, 8, 0, 8, 90), None),
    ] {
        assert_eq!(rest(&head(len, bits, compression, used, pixels)), expected, "{len} {bits} {compression} {used}");
    }
    assert_eq!(rest(&[0; 10]), None);
}

proptest! {
    #[test]
    fn opening_a_bitmap_always_ends(mut data in proptest::collection::vec(any::<u8>(), 24..200), fail in 0u32..30) {
        data[..2].copy_from_slice(b"BM");
        open(&data, fail);
    }
}
