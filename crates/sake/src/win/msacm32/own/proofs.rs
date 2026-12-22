//! 足した駆動部とのやり取りの手順の性質。Windows 実機との照合は guest/acmuser.c の縦断試験。

use super::script::{Answer, Script, Stop, Want, with_word, word};

/// 答えは覚えた順に一つずつ使い、尽きれば頼むことをそのまま返す。頼みが断られても、使った答えの数は変わらない。
#[kani::proof]
#[kani::unwind(4)]
fn acm_script_replay() {
    let values: [u32; 2] = kani::any();
    let known: usize = kani::any();
    kani::assume(known <= values.len());
    let past = values.map(|value| Answer { value, block: Vec::new() });
    let mut script = Script::new(&past[..known]);
    for value in &values[..known] {
        match script.ask(Want::Quiet) {
            Ok(answer) => assert_eq!(answer.value, *value),
            Err(_) => panic!("覚えた答えを使わなかった"),
        }
    }
    for _ in 0..2 {
        let size: u32 = kani::any();
        match script.ask(Want::Place(size)) {
            Err(Stop::Want(Want::Place(asked))) => assert_eq!(asked, size),
            _ => panic!("答えが尽きたのに頼まなかった"),
        }
    }
}

/// 語の読み書きは小さい端の順で、書いた語だけが変わる。中身の外は 0 と読み、書いても何も変えない。
#[kani::proof]
#[kani::unwind(13)]
fn acm_script_words() {
    let bytes: [u8; 11] = kani::any();
    let (at, other): (usize, usize) = (kani::any(), kani::any());
    let value: u32 = kani::any();
    let block = bytes.to_vec();
    let before = word(&block, other);
    match other {
        0 => assert_eq!(before, u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        1 => assert_eq!(before, u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])),
        _ => assert_eq!(before, 0),
    }
    let block = with_word(block, at, value);
    assert_eq!(block.len(), bytes.len());
    assert_eq!(word(&block, at), if at < 2 { value } else { 0 });
    assert!(other == at || word(&block, other) == before);
    assert_eq!((block[8], block[9], block[10]), (bytes[8], bytes[9], bytes[10]));
}
