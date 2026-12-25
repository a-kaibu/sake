use super::Pending;
use sake_save::{LoadError, read, write};

/// 前の版の sake が書いた、止まっている理由と、その中身。番号はスロット 7・世代 2・発行元 5。
/// 並べ方は docs/save.md から組んだもので、今の `write` の出力を写したものではない。
const SAVES: [(&[u8], &str); 20] = [
    (b"sake\x01\x01\x00", "Wait"),
    (b"sake\x01\x02\x00", "Sleep"),
    (b"sake\x01\x03\x03\x01\x01\x04", "Mutex { key: MutexKey(4) }"),
    (b"sake\x01\x04\x00", "Many"),
    (b"sake\x01\x05\x05\x01\x03\x80\xa0\x01", "Section { cs: 20480 }"),
    (b"sake\x01\x06\x22\x01\x0a\x01\x08\x01\x03\x80\xc0\x01\x02\x01\x00\x02\x14\x01\x12\x01\x03\x80\xa0\x01\x02\x0b\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05", "Pipe { outs: Read { buffer: Va(24576), count: Va(0) }, notice: Some(Notice { base: Va(20480), event: Some(Object#7.2@5) }) }"),
    (b"sake\x01\x07\x09\x01\x07\x01\x03\x80\xa0\x01\x02\x00", "FileLock { notice: Notice { base: Va(20480), event: None } }"),
    (b"sake\x01\x08\x08\x01\x03\x80\xa0\x01\x02\x01\x03", "Park { address: 20480, mark: 3 }"),
    (b"sake\x01\x09\x1d\x01\x0e\x01\x01\x02\x02\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x0b\x01\x09\x01\x01\x10\x02\x01 \x03\x010", "Port { port: PortKey { number: 2, ready: Object#7.2@5 }, want: One { count: Va(16), key: Va(32), overlapped: Va(48) } }"),
    (b"sake\x01\x0a\x0b\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05", "Overlapped { io: Io#7.2@5 }"),
    (b"sake\x01\x0b\x08\x01\x06\x02\x04\x01\x02\xac\x02", "Loader { resume: EndThread(300) }"),
    (b"sake\x01\x0c\x00", "Service"),
    (b"sake\x01\x0d\x00", "Reply"),
    (b"sake\x01\x0e\x00", "StepReply"),
    (b"sake\x01\x0f\x12\x01\x10\x01\x01\x01\x02\x03\x80\xa0\x01\x03\x03\x80\xc0\x01\x04\x01\x08", "Text(Text { block: 1, shared: Va(20480), buffer: Va(24576), size: Size(8) })"),
    (b"sake\x01\x10\x00", "MsgWait"),
    (b"sake\x01\x11\x08\x01\x06user32", "Leaf(User32)"),
    (b"sake\x01\x12\x1e\x01\x07\x01\x05\x01\x03\x80\xa0\x01\x02\x13\x01\x05\x03\x03\x01\x01\x09\x02\x0a\x01\x08\x01\x02\x80\x02\x02\x02\x89\x02", "Message { out: Guest(Va(20480)), filter: Filter { target: Window(Hwnd(9)), range: Some((256, 265)) } }"),
    (b"sake\x01\x131\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x07\x01\x05\x01\x03\x80\xc0\x01\x03\x03\x01\x01\x03\x04\x0c\x01\x01\x10\x02\x07\x02\x05\x01\x03\x80\xa0\x01\x05\x03\x01\x01&\x06\x00\x07\x01\x00", "Transfer { io: Io#7.2@5, direction: Read { buffer: Va(24576) }, file: Some(FileKey(3)), progress: Progress { done: 16, report: Counted(Va(20480)) }, error: Some(WinError(38)), fault: None, settled: false }"),
    (b"sake\x01\x14\x1c\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x01\x03\x03\x02\x05\x00\x04\x08\x01\x06\x01\x01\x01\x02\x01\x00", "Whole { io: Io#7.2@5, file: FileKey(3), reader: CursorFile, answer: Some(Answered { value: 1, error: WinError(0) }) }"),
];

/// 前の版の sake が書いた待機を読める。並べ方が変わればここで分かる (前の保存を読めるまま、新しい行を足す)。
#[test]
fn an_older_save_still_opens() {
    for (bytes, shown) in SAVES {
        let pending = read::<Pending>(bytes).expect(shown);
        assert_eq!(format!("{pending:?}"), shown);
        assert_eq!(write(&pending), bytes, "{shown}");
    }
}

/// GetWindowTextA の入れ物の大きさは正なので、0 の保存は壊れている。
#[test]
fn an_empty_text_buffer_is_refused() {
    let bytes = b"sake\x01\x0f\x10\x01\x0e\x01\x01\x01\x02\x02\x80\x20\x03\x02\x80\x20\x04\x01\x00";
    assert_eq!(read::<Pending>(bytes), Err(LoadError::Malformed));
}
