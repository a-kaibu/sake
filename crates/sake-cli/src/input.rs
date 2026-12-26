//! このプロセスの標準入力と、OS の乱数。標準入力は、待たずに様子を見られるように、別のスレッドが先に読む。

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use sake::host::StorageError;
use sake_linux::input::{Arrival, Input, Span};

/// 一度に読む長さ (Linux のパイプの大きさ)。
const PIECE: usize = 65_536;

/// 届いた塊か、読めなかったこと。空の塊は入力の終わり。
type Piece = Result<Vec<u8>, StorageError>;

/// 塊を読み終えた後、次の塊か終わりが読むスレッドから届くのを待つ長さ。閉じたパイプの終わりはこの間に届く。
const SETTLE: Duration = Duration::from_millis(10);

/// プロセスの標準入力。
pub(crate) struct StandardInput {
    pieces: Receiver<Piece>,
    /// 今の塊と、その中で読み終えた長さ。
    piece: Vec<u8>,
    done: usize,
    /// 今の塊より後に、もう受け取った塊。
    ahead: Option<Vec<u8>>,
    ended: bool,
}

/// `source` を終わりまで読み、塊を `pieces` へ送る。受け取る側が無くなれば止める。
///
/// # 契約
/// - 後: 届いた順の塊を送り、終われば空の塊を、読めなければその理由を送って戻る @test(sake-cli::bin/sake input::tests::waiting_sees_what_has_arrived)
fn pump(mut source: impl io::Read, pieces: &SyncSender<Piece>) {
    loop {
        let mut piece = vec![0; PIECE];
        let read = match source.read(&mut piece) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            read => read,
        };
        let last = !matches!(read, Ok(1..));
        let sent = pieces.send(read.map_err(|_| StorageError::Failed).map(|len| {
            piece.truncate(len);
            piece
        }));
        if last || sent.is_err() {
            return;
        }
    }
}

impl StandardInput {
    /// `source` を別のスレッドで読み始める。
    ///
    /// # 契約
    /// - 後: まだ何も読んでいない入力 @test(sake-cli::bin/sake input::tests::waiting_sees_what_has_arrived)
    pub(crate) fn new(source: impl io::Read + Send + 'static) -> StandardInput {
        let (sender, pieces) = sync_channel(1);
        std::thread::spawn(move || pump(source, &sender));
        StandardInput { pieces, piece: Vec::new(), done: 0, ahead: None, ended: false }
    }
}

impl Input for StandardInput {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        self.wait(None)?;
        Ok(self.piece.get(self.done..).unwrap_or(&[]))
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        if self.done < self.piece.len() {
            return Ok(Arrival::Bytes);
        }
        if self.ended {
            return Ok(Arrival::Ended);
        }
        let piece = match (self.ahead.take(), limit) {
            (Some(piece), _) => Ok(piece),
            (None, Some(limit)) => match self.pieces.recv_timeout(Duration::from_nanos(limit.nanos())) {
                Err(RecvTimeoutError::Timeout) => return Ok(Arrival::Nothing),
                Err(RecvTimeoutError::Disconnected) => Err(StorageError::Failed),
                Ok(piece) => piece,
            },
            (None, None) => self.pieces.recv().unwrap_or(Err(StorageError::Failed)),
        }?;
        self.ended = piece.is_empty();
        (self.piece, self.done) = (piece, 0);
        Ok(if self.ended { Arrival::Ended } else { Arrival::Bytes })
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        if self.ended {
            return Ok(true);
        }
        if self.ahead.is_none() {
            self.ahead = match self.pieces.recv_timeout(SETTLE) {
                Err(RecvTimeoutError::Timeout) => return Ok(false),
                Err(RecvTimeoutError::Disconnected) => return Err(StorageError::Failed),
                Ok(piece) => Some(piece?),
            };
        }
        Ok(self.ahead.as_ref().is_some_and(Vec::is_empty))
    }

    ///
    /// 篩型で絞らない: 長さの上限は届いた分で決まり、型の上では見えない
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn consume(&mut self, count: usize) {
        self.done = self.done.saturating_add(count);
    }

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (埋めるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> Result<(), StorageError>)]
    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        random(out)
    }
}

/// このコマンドを `span` だけ眠らせる。
///
/// # 契約
/// - 後: `span` 以上の時間が過ぎた @test(sake-cli::cli a_pipe_joins_linux_mac_and_windows_in_any_order)
pub(crate) fn sleep(span: Span) {
    std::thread::sleep(std::time::Duration::from_nanos(span.nanos()));
}

/// `out` を OS の乱数で埋める。
///
/// # 契約
/// - 拒む: OS が乱数を作れなければ `Failed`
/// - 後: `out` の全てが乱数 @test(sake-cli::bin/sake input::tests::random_bytes_differ)
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで埋めて止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (埋めるだけ)
pub(crate) fn random(out: &mut [u8]) -> Result<(), StorageError> {
    getrandom::fill(out).map_err(|_| StorageError::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn waiting_sees_what_has_arrived() {
        let (reader, mut writer) = io::pipe().unwrap();
        let mut input = StandardInput::new(reader);
        assert_eq!(input.wait(Some(Span::from_nanos(0))).unwrap(), Arrival::Nothing);
        assert_eq!(input.wait(Some(Span::from_nanos(1_000_000))).unwrap(), Arrival::Nothing);
        writer.write_all(b"abc").unwrap();
        assert_eq!(input.wait(None).unwrap(), Arrival::Bytes);
        assert_eq!(input.arrived().unwrap(), b"abc");
        input.consume(2);
        assert_eq!(input.wait(Some(Span::from_nanos(0))).unwrap(), Arrival::Bytes);
        assert_eq!(input.arrived().unwrap(), b"c");
        input.consume(1);
        drop(writer);
        assert_eq!(input.wait(None).unwrap(), Arrival::Ended);
        // 終わった入力は、何度見ても終わっている。
        assert_eq!(input.arrived().unwrap(), b"");
        assert_eq!(input.wait(None).unwrap(), Arrival::Ended);
    }

    #[test]
    fn a_closed_writer_is_seen_before_the_data_is_read() {
        let (reader, mut writer) = io::pipe().unwrap();
        let mut input = StandardInput::new(reader);
        writer.write_all(b"abc").unwrap();
        assert_eq!(input.wait(None).unwrap(), Arrival::Bytes);
        assert!(!input.closed().unwrap());
        drop(writer);
        assert!(input.closed().unwrap());
        assert_eq!(input.arrived().unwrap(), b"abc");
        input.consume(3);
        assert_eq!(input.wait(None).unwrap(), Arrival::Ended);
        assert!(input.closed().unwrap());
    }

    #[test]
    fn random_bytes_differ() {
        let mut input = StandardInput::new(io::empty());
        let [mut first, mut second] = [[0; 32]; 2];
        input.random(&mut first).unwrap();
        input.random(&mut second).unwrap();
        assert_ne!(first, second);
        assert_ne!(first, [0; 32]);
    }

    #[test]
    fn a_broken_source_is_reported() {
        struct Broken;
        impl io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::Other.into())
            }
        }
        assert_eq!(StandardInput::new(Broken).arrived(), Err(StorageError::Failed));
    }
}
