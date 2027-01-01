//! ウィンドウの中の写し (巻き上げ) で、文字が画素と一緒に動くこと。

use proptest::prelude::*;

use super::{GC, WINDOW, pair, request, running, words};

/// 主のウィンドウの `from` から `size` を `to` へ写す要求。
fn copy((from_x, from_y): (u16, u16), (to_x, to_y): (u16, u16), (width, height): (u16, u16)) -> Vec<u8> {
    request(62, 0, &words(&[WINDOW, WINDOW, GC, pair(from_x, from_y), pair(to_x, to_y), pair(width, height)]))
}

/// 基準の点 `(10, y)` に `letters` を書く要求。
fn text(y: u16, letters: &[u8]) -> Vec<u8> {
    let mut body = words(&[WINDOW, GC, pair(10, y)]);
    body.extend_from_slice(letters);
    request(76, u8::try_from(letters.len()).unwrap(), &body)
}

#[test]
fn scrolled_text_moves_with_its_pixels() {
    let (mut server, client) = running();
    server.receive(client, &text(90, b"Below")).unwrap().unwrap();
    // 下の行を上の行の所へ引き上げる。覆われた行は消える。
    server.receive(client, &copy((0, 70), (0, 0), (200, 30))).unwrap().unwrap();
    let tree = server.scene().to_string();
    assert_eq!(tree.matches("\"Below\"").count(), 2, "{tree}");
    assert!(!tree.contains("\"Hello\""), "{tree}");
}

proptest! {
    /// 何も無い所への写しは、写した先に重ならない元の文字を残し、写した先に同じ文字を足す。
    #[test]
    fn a_copy_below_keeps_the_source_text(down in 30_u16..60) {
        let (mut server, client) = running();
        server.receive(client, &copy((0, 10), (0, down.saturating_add(10)), (100, 14))).unwrap().unwrap();
        let tree = server.scene().to_string();
        prop_assert_eq!(tree.matches("\"Hello\"").count(), 2);
    }
}

/// `ImageText16` と `PolyText16` の字は、上位のバイトが 0 なら、その字として画面に残る。
#[test]
fn two_byte_text_is_on_the_screen() {
    let (mut server, client) = running();
    let mut body = words(&[WINDOW, GC, pair(10, 60)]);
    body.extend_from_slice(&[0, b'H', 0, b'i']);
    server.receive(client, &request(77, 2, &body)).unwrap().unwrap();
    let mut body = words(&[WINDOW, GC, pair(10, 80)]);
    body.extend_from_slice(&[2, 0, 0, b'o', 0, b'k']);
    server.receive(client, &request(75, 0, &body)).unwrap().unwrap();
    let tree = server.scene().to_string();
    assert!(tree.contains("\"Hi\"") && tree.contains("\"ok\""), "{tree}");
}
