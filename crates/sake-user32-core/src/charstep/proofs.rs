//! 文字の戻り方の証明 (docs/proofs.tsv)。

use super::{Marked, is_lead, prev_units, prev_width};

/// 戻る文字のバイトの数: 任意の二つの先頭のバイトの範囲と長さ 1 から 5 のバイトで、今の 2 つ前から続く先頭のバイトの数の
/// 偶奇で決めた頭は、初めから文字ごとに進んで次の頭が今以上になる文字の頭と同じ。
#[kani::proof]
#[kani::unwind(7)]
fn user_char_prev_offset() {
    let leads: [(u8, u8); 2] = kani::any();
    let bytes: [u8; 5] = kani::any();
    let len: usize = kani::any();
    kani::assume((1..=5).contains(&len));
    let mut head = 0usize;
    loop {
        let next = head + if is_lead(&leads, bytes[head]) { 2 } else { 1 };
        if next >= len {
            break;
        }
        head = next;
    }
    let mut run = 0usize;
    while run + 1 < len && is_lead(&leads, bytes[len - 2 - run]) {
        run += 1;
    }
    assert_eq!(head, len - prev_width(run as u32) as usize);
}

/// CharPrevW の戻る単位の数: 任意の印の並びで、戻った先は初めより前にならず、初めまで全て印でなければ印でない字の上で、
/// 間は全て印。
#[kani::proof]
#[kani::unwind(8)]
fn user_char_prev_units() {
    let marks: [bool; 6] = kani::any();
    let len: usize = kani::any();
    kani::assume((1..=6).contains(&len));
    let mut run = 0usize;
    while run < len && marks[len - 1 - run] {
        run += 1;
    }
    let back = prev_units(Marked { len: len as u32, marks: run as u32 }) as usize;
    assert!((1..=len).contains(&back));
    let landed = len - back;
    let all_marks = marks[..len].iter().all(|mark| *mark);
    assert_eq!(marks[landed], all_marks);
    assert_eq!(back == 1, all_marks || !marks[len - 1]);
    let mut at = landed + 1;
    while at < len {
        assert!(marks[at]);
        at += 1;
    }
}
