use super::{Walk, Walked, Within};
use crate::incoming::{Ask, Chunk};
use crate::incoming::fake::Fake;
use proptest::prelude::*;

/// 名前と中身の長さの塊を並べたファイル。
fn file(chunks: &[(&[u8; 4], usize)]) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
    for &(name, len) in chunks {
        data.extend_from_slice(&u32::try_from(len).unwrap().to_be_bytes());
        data.extend_from_slice(name);
        data.extend(std::iter::repeat_n(7, len.saturating_add(4)));
    }
    data
}

/// たどり終えるまで回して、呼び順の記録と終わり方を返す。`fail` 番目 (1 から) の呼び出しは失敗する。
fn run(data: &[u8], fail: u32) -> (String, Walked) {
    let (mut walk, mut ask) = begun(data);
    let (mut stream, mut calls) = (Fake::new(data), 0_u32);
    loop {
        calls = calls.saturating_add(1);
        let mut answer = stream.answer(&ask);
        if calls == fail {
            answer.result = 0x8004_1234;
        }
        match walk.step(&answer) {
            Walked::Ask(next) => ask = next,
            done @ (Walked::Done | Walked::Unmeasured) => return (stream.trace(), done),
        }
    }
}

/// `data` の初めからの流れをたどり始める。
fn begun(data: &[u8]) -> (Walk, Ask) {
    Walk::new(Within { base: 0, size: u64::try_from(data.len()).unwrap() }, None)
}

/// 測定の「plain」: IHDR、画素、終わり。
fn plain() -> Vec<u8> {
    file(&[(b"IHDR", 13), (b"IDAT", 37), (b"IEND", 0)])
}

#[test]
fn every_chunk_is_visited() {
    assert_eq!(run(&plain(), 0), ("s0:8 r8 s0:16 r17 s0:33 r8 s0:82 r8".to_owned(), Walked::Done));
    // パレットは見出しだけ、透明色と解像度は中身も読む。
    let indexed = file(&[(b"IHDR", 13), (b"PLTE", 48), (b"tRNS", 3), (b"IDAT", 27), (b"IEND", 0)]);
    assert_eq!(run(&indexed, 0).0, "s0:8 r8 s0:16 r17 s0:33 r8 s0:93 r8 s0:101 r7 s0:108 r8 s0:147 r8");
    // 途中で切れた塊の中身は読まない。
    assert_eq!(run(&plain()[..60], 0).0, "s0:8 r8 s0:16 r17 s0:33 r8");
    let cut = file(&[(b"IHDR", 13), (b"tEXt", 9)]);
    assert_eq!(run(&cut[..cut.len() - 2], 0).1, Walked::Unmeasured);
}

#[test]
fn metadata_chunks_are_collected() {
    let data = file(&[(b"IHDR", 13), (b"iCCP", 18), (b"IDAT", 37), (b"iCCP", 18), (b"prIv", 3), (b"IEND", 0)]);
    let (mut walk, mut ask) = begun(&data);
    let mut stream = Fake::new(&data);
    while let Walked::Ask(next) = walk.step(&stream.answer(&ask)) {
        ask = next;
    }
    let names: Vec<_> = walk.blocks().iter().map(|block| &block.name).collect();
    assert_eq!(names, [b"iCCP", b"iCCP", b"prIv"]);
    // 中身を読めなかった塊は覚えない。
    let data = file(&[(b"IHDR", 13), (b"tEXt", 9), (b"IEND", 0)]);
    let (mut walk, mut ask) = begun(&data);
    let mut stream = Fake::new(&data);
    let mut calls = 0_u32;
    while let Walked::Ask(next) = {
        calls = calls.saturating_add(1);
        let mut answer = stream.answer(&ask);
        if calls == 7 {
            answer.result = 0x8004_1234;
        }
        walk.step(&answer)
    } {
        ask = next;
    }
    assert!(walk.blocks().is_empty());
    // 見出しの iCCP は、たどる前に中身を読み直す。
    let color = Chunk { at: 33, header: *b"\0\0\0\x12iCCP", body: Vec::new() };
    assert_eq!(Walk::new(Within { base: 0, size: 100 }, Some(&color)).1, crate::incoming::Ask::Go { at: 41 });
}

#[test]
fn failures_stop_or_skip() {
    for (fail, log) in [
        // 見出しの移動と読みの失敗はそこで終わる。
        (1, "s0:8"),
        (2, "s0:8 r8"),
        (5, "s0:8 r8 s0:16 r17 s0:33"),
        // 中身の移動の失敗は中身を、読みの失敗はそのまま次の塊へ。
        (3, "s0:8 r8 s0:16 s0:33 r8 s0:82 r8"),
        (4, "s0:8 r8 s0:16 r17 s0:33 r8 s0:82 r8"),
    ] {
        assert_eq!(run(&plain(), fail).0, log, "{fail}");
    }
}

proptest! {
    #[test]
    fn walking_always_ends(data in proptest::collection::vec(any::<u8>(), 8..200), fail in 0u32..8) {
        run(&data, fail);
    }
}
