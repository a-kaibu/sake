use super::Pending;
use sake_save::{read, write};

/// 前の版の sake が書いた、止まっている理由と、その中身。番号はスロット 7・世代 2・発行元 5。
/// 並べ方は docs/save.md から組んだもので、今の `write` の出力を写したものではない。
const SAVES: [(&[u8], &str); 16] = [
    (b"sake\x01\x01\x00", "Wait"),
    (b"sake\x01\x02\x00", "Sleep"),
    (b"sake\x01\x03\x03\x01\x01\x04", "Mutex { key: MutexKey(4) }"),
    (b"sake\x01\x04\x00", "Many"),
    (b"sake\x01\x05\x05\x01\x03\x80\xa0\x01", "Section { cs: 20480 }"),
    (b"sake\x01\x06%\x01\n\x01\x08\x01\x03\x80\xc0\x01\x02\x01\x00\x02\x17\x01\x15\x01\x03\x80\xa0\x01\x02\x0b\x01\t\x01\x01\x07\x02\x01\x02\x03\x01\x05\x03\x01\x00", "Pipe { outs: Read { buffer: Va(24576), count: Va(0) }, notice: Some(Notice { base: Va(20480), event: Some(Object#7.2@5), silent: false }) }"),
    (b"sake\x01\x07\x0c\x01\n\x01\x03\x80\xa0\x01\x02\x00\x03\x01\x00", "FileLock { notice: Notice { base: Va(20480), event: None, silent: false } }"),
    (b"sake\x01\x07\x0c\x01\n\x01\x03\x80\xa0\x01\x02\x00\x03\x01\x01", "FileLock { notice: Notice { base: Va(20480), event: None, silent: true } }"),
    (b"sake\x01\x08\x08\x01\x03\x80\xa0\x01\x02\x01\x03", "Park { address: 20480, mark: 3 }"),
    (b"sake\x01\x09\x1d\x01\x0e\x01\x01\x02\x02\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x0b\x01\x09\x01\x01\x10\x02\x01 \x03\x010", "Port { port: PortKey { number: 2, ready: Object#7.2@5 }, want: One { count: Va(16), key: Va(32), overlapped: Va(48) } }"),
    (b"sake\x01\x0a\x0b\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05", "Overlapped { io: Io#7.2@5 }"),
    (b"sake\x01\x0b\x08\x01\x06\x02\x04\x01\x02\xac\x02", "Loader { resume: EndThread(300) }"),
    (b"sake\x01\x0c\x00", "Service"),
    (b"sake\x01\x11\x08\x01\x06user32", "Leaf(User32)"),
    (b"sake\x01\x131\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x07\x01\x05\x01\x03\x80\xc0\x01\x03\x03\x01\x01\x03\x04\x0c\x01\x01\x10\x02\x07\x02\x05\x01\x03\x80\xa0\x01\x05\x03\x01\x01&\x06\x00\x07\x01\x00", "Transfer { io: Io#7.2@5, direction: Read { buffer: Va(24576) }, file: Some(FileKey(3)), progress: Progress { done: 16, report: Counted(Va(20480)) }, error: Some(WinError(38)), fault: None, settled: false }"),
    (b"sake\x01\x14\x24\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05\x02\x01\x03\x03\x0a\x04\x08\x01\x06user32\x04\x08\x01\x06\x01\x01\x01\x02\x01\x00", "Whole { io: Io#7.2@5, file: FileKey(3), reader: Leaf(User32), answer: Some(Answered { value: 1, error: WinError(0) }) }"),
];

/// 欄を足す前の版が書いた並び。今の版は足した欄も書くので、読むことだけを確かめる (無い欄は absent の値)。
const WITHOUT_LATER_FIELDS: [(&[u8], &str); 2] = [
    (b"sake\x01\x06\x22\x01\x0a\x01\x08\x01\x03\x80\xc0\x01\x02\x01\x00\x02\x14\x01\x12\x01\x03\x80\xa0\x01\x02\x0b\x01\x09\x01\x01\x07\x02\x01\x02\x03\x01\x05", "Pipe { outs: Read { buffer: Va(24576), count: Va(0) }, notice: Some(Notice { base: Va(20480), event: Some(Object#7.2@5), silent: false }) }"),
    (b"sake\x01\x07\x09\x01\x07\x01\x03\x80\xa0\x01\x02\x00", "FileLock { notice: Notice { base: Va(20480), event: None, silent: false } }"),
];

/// 前の版の sake が書いた待機を読める。並べ方が変わればここで分かる (前の保存を読めるまま、新しい行を足す)。
#[test]
fn an_older_save_still_opens() {
    for (bytes, shown) in SAVES {
        let pending = read::<Pending>(bytes).expect(shown);
        assert_eq!(format!("{pending:?}"), shown);
        assert_eq!(write(&pending), bytes, "{shown}");
    }
    for (bytes, shown) in WITHOUT_LATER_FIELDS {
        let pending = read::<Pending>(bytes).expect(shown);
        assert_eq!(format!("{pending:?}"), shown);
    }
}
