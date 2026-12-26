use super::{Block, Reading, Taken};
use crate::incoming::fake::Fake;
use proptest::prelude::*;

/// 位置 8 から名前と中身の塊を並べたファイルと、その塊。
fn file(chunks: &[(&[u8; 4], &[u8])]) -> (Vec<u8>, Vec<Block>) {
    let mut data = vec![0; 8];
    let mut blocks = Vec::new();
    for &(name, body) in chunks {
        let len = u32::try_from(body.len()).unwrap();
        blocks.push(Block { name: *name, at: u64::try_from(data.len()).unwrap(), len });
        data.extend_from_slice(&len.to_be_bytes());
        data.extend_from_slice(name);
        data.extend_from_slice(body);
        data.extend_from_slice(&[0; 4]);
    }
    (data, blocks)
}

/// 読み終えるまで回して、呼び順の記録と終わり方を返す。流れは終わりにある。`fail` 番目 (1 から) の呼び出しは失敗する。
fn run(chunks: &[(&[u8; 4], &[u8])], colour: u8, fail: u32) -> (String, Taken) {
    let (data, blocks) = file(chunks);
    let mut stream = Fake::new(&data);
    let end = u64::try_from(data.len()).unwrap();
    stream.answer(&crate::incoming::Ask::Back { at: end });
    stream.log.clear();
    let (mut reading, mut taken) = Reading::new(blocks, colour);
    let mut calls = 0_u32;
    while let Taken::Ask(ask) = taken {
        calls = calls.saturating_add(1);
        let mut answer = stream.answer(&ask);
        if calls == fail {
            answer.result = 0x8004_1234;
        }
        taken = reading.step(&answer);
    }
    (stream.trace(), taken)
}

#[test]
fn each_kind_is_read_in_its_own_way() {
    let text = run(&[(b"tEXt", b"Title\0abc")], 2, 0);
    assert_eq!(text, ("s1:0 s0:8n r17 s0:29n s1:0 s0:8n r4 s0:29n s1:0 s0:12n r4 s0:29n s1:0 s0:16n r9 s0:29n".to_owned(), Taken::Done));
    let gamma = run(&[(b"gAMA", &[0; 4])], 2, 0).0;
    assert_eq!(gamma, "s1:0 s0:8n r12 s0:24n s1:0 s0:8n r4 s0:24n s1:0 s0:12n r4 s0:24n s1:0 s0:16n r4 s0:24n");
    let time = run(&[(b"tIME", &[0; 7])], 2, 0).0;
    assert_eq!(time.split(" r").map(|part| part.split(' ').next().unwrap()).skip(1).collect::<Vec<_>>(), ["15", "4", "4", "2", "1", "1", "1", "1", "1"]);
    // 長さの違う塊は長さを読み直すだけ、ほかの塊は丸ごと読む。
    assert_eq!(run(&[(b"sRGB", &[0; 2])], 2, 0).0, "s1:0 s0:8n r10 s0:22n s1:0 s0:8n r4 s0:22n");
    assert_eq!(run(&[(b"prIv", b"abc")], 2, 0).0, "s1:0 s0:8n r11 s0:23n s1:0 s0:8n r11 s0:23n");
    assert_eq!(run(&[], 2, 0), (String::new(), Taken::Done));
}

#[test]
fn failures_follow_the_kind() {
    let chunks: &[(&[u8; 4], &[u8])] = &[(b"gAMA", &[0; 4]), (b"prIv", b"abc")];
    // 初めの読みはどの塊でも失敗させる。
    for fail in 1..=4 {
        assert_eq!(run(chunks, 2, fail).1, Taken::Failed(0x8004_1234), "{fail}");
    }
    // 決まった塊の欄の失敗は、その塊を読むのをやめる。読みの失敗の後も元の位置へ戻る。
    let (log, done) = run(chunks, 2, 7);
    assert_eq!(done, Taken::Done);
    assert!(log.contains("r4 s0:39n s1:0 s0:24n r11"), "{log}");
    assert_eq!(run(&[(b"tEXt", b"a\0b")], 2, 7).1, Taken::Failed(0x8004_1234));
}

#[test]
fn broken_text_stops() {
    assert_eq!(run(&[(b"tEXt", b"nozero")], 2, 0).1, Taken::Failed(0x8007_0057));
    assert_eq!(run(&[(b"tEXt", b"")], 2, 0).1, Taken::Failed(0x8007_0057));
    assert_eq!(run(&[(b"iTXt", b"Title")], 2, 0).1, Taken::Unmeasured);
    assert_eq!(run(&[(b"iTXt", b"Title\0\0\0en\0T\0abc")], 2, 0).1, Taken::Done);
    assert_eq!(run(&[(b"iCCP", b"name\0\0x")], 2, 0).1, Taken::Done);
    assert_eq!(run(&[(b"hIST", &[0; 4])], 2, 0).1, Taken::Unmeasured);
    assert_eq!(run(&[(b"bKGD", &[0; 2])], 0, 0).1, Taken::Unmeasured);
}

proptest! {
    #[test]
    fn reading_always_ends(body in proptest::collection::vec(any::<u8>(), 0..50), name in "[a-zA-Z]{4}", colour in 0u8..7, fail in 0u32..60) {
        let name: [u8; 4] = name.as_bytes().try_into().unwrap();
        run(&[(&name, &body), (b"tEXt", &body)], colour, fail);
    }
}
