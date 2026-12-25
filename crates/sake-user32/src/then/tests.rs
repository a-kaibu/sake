use super::{UserThen, Wait};
use sake_save::{LoadError, read, write};

/// 前の版の sake が書いた待ち。並べ方は docs/save.md から組んだもので、今の `write` の出力を写したものではない。
const WAITS: [(&[u8], &str); 4] = [
    (b"sake\x01\x01\x00", "Reply"),
    (b"sake\x01\x02\x00", "StepReply"),
    (b"sake\x01\x03\x12\x01\x10\x01\x01\x01\x02\x03\x80\xa0\x01\x03\x03\x80\xc0\x01\x04\x01\x08", "Text(Text { block: 1, shared: Va(20480), buffer: Va(24576), size: Size(8) })"),
    (b"sake\x01\x05\x1e\x01\x07\x01\x05\x01\x03\x80\xa0\x01\x02\x13\x01\x05\x03\x03\x01\x01\x09\x02\x0a\x01\x08\x01\x02\x80\x02\x02\x02\x89\x02", "Message { out: Guest(Va(20480)), filter: Filter { target: Window(Hwnd(9)), range: Some((256, 265)) } }"),
];

/// 前の版の sake が書いた、手続きが戻った後の続き。
const THENS: [(&[u8], &str); 2] = [
    (b"sake\x01\x07\x00", "Sequence"),
    (b"sake\x01\x06\x15\x01\x13\x01\x01\x09\x02\x01\x10\x03\x01\x07\x04\x01\x20\x05\x02\x01\x00\x06\x01\x00", "Stream(Streaming { hwnd: Hwnd(9), stream: 16, cookie: 7, callback: 32, format: Text, text: Document(0) })"),
];

/// 前の版の sake が書いた待ちと続きを読める。並べ方が変わればここで分かる (前の保存を読めるまま、新しい行を足す)。
#[test]
fn an_older_save_still_opens() {
    for (bytes, shown) in WAITS {
        let wait = read::<Wait>(bytes).expect(shown);
        assert_eq!(format!("{wait:?}"), shown);
        assert_eq!(write(&wait), bytes, "{shown}");
    }
    for (bytes, shown) in THENS {
        let then = read::<UserThen>(bytes).expect(shown);
        assert_eq!(format!("{then:?}"), shown);
        assert_eq!(write(&then), bytes, "{shown}");
    }
}

/// GetWindowTextA の入れ物の大きさは正なので、0 の保存は壊れている。
#[test]
fn an_empty_text_buffer_is_refused() {
    let bytes = b"sake\x01\x03\x10\x01\x0e\x01\x01\x01\x02\x02\x80\x20\x03\x02\x80\x20\x04\x01\x00";
    assert_eq!(read::<Wait>(bytes), Err(LoadError::Malformed));
}
