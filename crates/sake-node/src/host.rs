//! JavaScript の関数の上の [`sake::host::Host`]。振る舞いは [`sake::host::native::NativeHost`]
//! と同じ: 記憶域の根のディレクトリは JavaScript が決め、要求は受けた時点で終端する。

use std::collections::VecDeque;

use kome::{HostError, Instant, InstanceId, IoId, IoOutcome};
use sake::host::{Clock, WallClock, Console, Control, Create, Runs, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};

use crate::imports;

/// JavaScript の上のホスト。
#[derive(Debug, Default)]
pub struct JsHost {
    finished: VecDeque<Finished>,
    runs: Runs,
}

/// 開き方を JavaScript へ渡す番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る。
///
/// # 契約
/// - 前: なし
/// - 後: 開き方 `how` の JavaScript の番号 (1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る)
const fn how_bits(how: OpenHow) -> u32 {
    let create = match how.create {
        Create::Never => 0,
        Create::IfMissing => 8,
        Create::New => 16,
    };
    (if how.read { 1 } else { 0 }) | (if how.write { 2 } else { 0 }) | (if how.truncate { 4 } else { 0 }) | create
}

/// JavaScript の失敗の番号を戻す。知らない番号は止める失敗にする。
///
/// # 契約
/// - 前: なし
/// - 後: JavaScript の失敗の番号 `code` の StorageError。知らない番号は Failed
fn storage_error(code: i64) -> StorageError {
    u32::try_from(code).ok().and_then(|code| StorageError::from_code(HostError::new(code))).unwrap_or(StorageError::Failed)
}

impl JsHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: JavaScript が失敗の番号を返すか、長さが usize に収まらなければ `Err`
    /// - 後: 読み出しなら (読んだバイト数, 読んだバイト)、書き込みなら (書いたバイト数, 空)
    fn transfer(transfer: &Transfer) -> Result<(u64, Vec<u8>), StorageError> {
        match transfer {
            Transfer::Read { file, offset, len } => {
                let mut data = vec![0; usize::try_from(*len).map_err(|_| StorageError::Failed)?];
                let got = imports::read(file.0, *offset, &mut data);
                let got = u64::try_from(got).map_err(|_| storage_error(got.saturating_neg()))?;
                data.truncate(usize::try_from(got).map_err(|_| StorageError::Failed)?);
                Ok((got, data))
            }
            Transfer::Write { file, offset, data } => {
                let put = imports::write(file.0, *offset, data);
                let put = u64::try_from(put).map_err(|_| storage_error(put.saturating_neg()))?;
                Ok((put, Vec::new()))
            }
        }
    }
}

impl Storage for JsHost {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let joined = path.parts().join("\0");
        let (token, existed, len) = imports::open(joined.as_bytes(), how_bits(how)).map_err(|code| storage_error(i64::from(code)))?;
        Ok(Opened { file: FileToken(token), existed, len })
    }

    fn close(&mut self, file: FileToken) {
        imports::close(file.0);
    }

    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match JsHost::transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: error.code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    fn next_ready(&mut self) -> Option<Instant> {
        if self.finished.is_empty() { None } else { Some(Instant::ZERO) }
    }
}

impl Clock for JsHost {
    fn now(&mut self) -> Instant {
        Instant::from_nanos(imports::now())
    }

    fn wall(&mut self) -> WallClock {
        let (utc, bias) = imports::wall();
        WallClock { utc, bias }
    }

    fn sleep_until(&mut self, at: Instant) {
        imports::sleep_until(at.nanos());
    }

    fn ran(&mut self, _steps: u64) {}
}

impl Screen for JsHost {
    // Node の実行は画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの振る舞いは
    // 変わらない。
    fn frame(&mut self, _frame: Frame) {}
}

impl Speaker for JsHost {
    // Node の試験のホストは音の装置を持たない。鳴らした音はゲストへ何も返さないので、捨てても
    // ゲストの振る舞いは変わらない (ブラウザの再生は公開 API の接続で作る、段階 D1)。
    fn sound(&mut self, _sound: Sound) {}
}

impl Input for JsHost {
    // Node の試験のホストは入力の機器を持たない (ブラウザの入力は公開 API の接続で作る、段階 D1)。
    fn input(&mut self, _now: Instant) -> Option<InputEvent> {
        None
    }

    fn next_input(&mut self) -> Option<Instant> {
        None
    }
}

impl Console for JsHost {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        let number = match stream {
            Stream::Out => 0,
            Stream::Err => 1,
        };
        if imports::console(number, bytes) == 0 { Ok(()) } else { Err(StorageError::Failed) }
    }
}

impl Control for JsHost {
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    fn halted(&mut self) -> bool {
        false
    }
}
