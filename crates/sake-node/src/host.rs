//! JavaScript の関数の上の [`sake::host::Host`]。振る舞いは sake-host-native の `NativeHost`
//! と同じ: 記憶域の根のディレクトリは JavaScript が決め、要求は受けた時点で終端する。

use std::collections::VecDeque;

use kome::{HostError, Instant, InstanceId, IoId, IoOutcome};
use sake::text::Wtf8;
use sake::host::{Browser, Page, Change, Clock, WallClock, Console, Control, Create, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Opened, Ready, Relocate, Relocation, Sound, Speaker, Screen, Frame, Namespace, Transfers, StorageError, Stream, Ticket, Transfer};

use sake_linux::input;

use crate::imports;

/// JavaScript の上のホスト。
#[derive(Debug, Default)]
pub struct JsHost {
    finished: VecDeque<Finished>,
    runs: Runs,
    /// ベンチの台本の駆動 (node/run.mjs の --bench)。無ければ入力の機器が無い。
    bench: Option<sake::host::bench::Driver>,
}

/// 初めに全て届いている標準入力 (まだ読んでいない残りは `at` から後ろ) と、JavaScript の乱数。
#[derive(Debug)]
pub struct JsInput {
    bytes: Vec<u8>,
    at: usize,
}

impl JsInput {
    /// # 契約
    /// - 後: `bytes` の始めから読む標準入力 @test(a_sort_on_node_reads_the_standard_input)
    ///
    /// 篩型で絞らない: 長さはどの値でも (JavaScript が決める)
    #[flux_rs::spec(fn(Vec<u8>) -> JsInput)]
    pub const fn new(bytes: Vec<u8>) -> JsInput {
        JsInput { bytes, at: 0 }
    }
}

impl input::Input for JsInput {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        Ok(self.bytes.get(self.at..).unwrap_or(&[]))
    }

    fn wait(&mut self, _limit: Option<input::Span>) -> Result<input::Arrival, StorageError> {
        Ok(if self.at < self.bytes.len() { input::Arrival::Bytes } else { input::Arrival::Ended })
    }

    ///
    /// 篩型で絞らない: 長さの上限は届いた分で決まり、型の上では見えない
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn consume(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
    }

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (埋めるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> Result<(), StorageError>)]
    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        if imports::random(out) == 0 { Ok(()) } else { Err(StorageError::Failed) }
    }
}

/// JavaScript の単調な時計 (ナノ秒)。プロファイラーの記録器が枠の時間を計る。
pub struct JsClock;

impl sake_meter::recorder::Clock for JsClock {
    ///
    /// 篩型で絞らない: 時刻はどの値でも (ホストの時計を写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now_ns(&mut self) -> u64 {
        imports::now()
    }
}

/// 開き方を JavaScript へ渡す番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る。
///
/// # 契約
/// - 後: 開き方 `how` の JavaScript の番号 (1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(OpenHow) -> u32)]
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
/// - 後: JavaScript の失敗の番号 `code` の StorageError。知らない番号は Failed
///
/// 篩型で絞らない: 符号はどの値でも (写すだけ)
#[flux_rs::spec(fn(i64) -> StorageError)]
fn storage_error(code: i64) -> StorageError {
    u32::try_from(code).ok().and_then(|code| StorageError::from_code(HostError::new(code))).unwrap_or(StorageError::Failed)
}

impl JsHost {
    /// ベンチの台本の駆動 ([`sake::host::bench::Driver`]) を入力の機器にしたホスト。
    ///
    /// # 契約
    /// - 後: ゲストの書く `BENCH-WAIT` の行に答えてクリックを入力として返すホスト @test(the_node_bench_driver_clicks_through_a_wait)
    #[must_use]
    pub fn with_bench() -> JsHost {
        JsHost { bench: Some(sake::host::bench::Driver::default()), ..JsHost::default() }
    }

    /// # 契約
    /// - 拒む: JavaScript が失敗の番号を返すか、長さが usize に収まらなければ `Err`
    /// - 後: 読み出しなら (読んだバイト数, 読んだバイト)、書き込みなら (書いたバイト数, 空)、長さを変える要求なら (0, 空)
    ///
    /// 篩型で絞らない: 転送の大きさはどの値でも (ホストへ渡すだけ)
    #[flux_rs::spec(fn(&Transfer) -> Result<(u64, Vec<u8>), StorageError>)]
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
                let put = imports::write(file.0, *offset, data.bytes());
                let put = u64::try_from(put).map_err(|_| storage_error(put.saturating_neg()))?;
                Ok((put, Vec::new()))
            }
            Transfer::Resize { file, len } => {
                imports::resize(file.0, *len).map_err(|code| storage_error(i64::from(code)))?;
                Ok((0, Vec::new()))
            }
        }
    }
}

impl Namespace for JsHost {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let joined = joined(path);
        let (token, existed, len) = imports::open(&joined, how_bits(how)).map_err(|code| storage_error(i64::from(code)))?;
        Ok(Opened { file: FileToken(token), existed, len })
    }

    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let joined = joined(path);
        let number = match change {
            Change::CreateDirectory => 0,
            Change::RemoveDirectory => 1,
            Change::RemoveFile => 2,
            Change::CreateTree => 3,
        };
        imports::change(&joined, number).map_err(|code| storage_error(i64::from(code)))
    }

    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        imports::relocate(&joined(from), &joined(to), relocation_bits(how)).map_err(storage_error)
    }

    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let joined = joined(path);
        let bytes = imports::list(&joined).map_err(|code| storage_error(i64::from(code)))?;
        let mut listed = parse_listing(&bytes).ok_or(StorageError::Failed)?;
        listed.sort();
        Ok(listed)
    }

    fn close(&mut self, file: FileToken) {
        imports::close(file.0);
    }
}

impl Transfers for JsHost {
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

    fn next_ready(&mut self) -> Ready {
        // 要求は受けた時点で終端しているので、時刻の分からない要求は無い。
        if self.finished.is_empty() { Ready::Idle } else { Ready::At(Instant::ZERO) }
    }

    fn await_ready(&mut self, until: Option<Instant>) {
        if self.finished.is_empty()
            && let Some(until) = until
        {
            imports::sleep_until(until.nanos());
        }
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

    ///
    /// 篩型で絞らない: 歩数はどの値でも (受け流すだけ)
    #[flux_rs::spec(fn(&mut Self, u64) -> ())]
    fn ran(&mut self, _steps: u64) {}
}

impl Screen for JsHost {
    // Node の実行は画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの振る舞いは
    // 変わらない。ベンチの駆動にはクライアントの左上を伝える。
    fn frame(&mut self, frame: Frame) {
        if let Some(bench) = &mut self.bench {
            bench.frame(&frame);
        }
    }
}

impl Speaker for JsHost {
    // Node の試験のホストは音の装置を持たない。鳴らした音はゲストへ何も返さないので、捨てても
    // ゲストの振る舞いは変わらない (ブラウザの再生は公開 API の接続で作る、段階 D1)。
    fn sound(&mut self, _sound: Sound) {}
}

impl Browser for JsHost {
    // Node の実行は HTML を描く所を持たない。部品の変化はゲストへ何も返さないので、捨ててもゲストの振る舞いは
    // 変わらない (記録つきの実行は sake::trace が文書の SHA-256 を残す)。
    fn page(&mut self, _page: Page) {}
}

impl Input for JsHost {
    // Node の試験のホストの入力の機器はベンチの駆動だけ (ブラウザの入力は公開 API の接続で作る、段階 D1)。
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.bench.as_mut().and_then(|bench| bench.input(now))
    }

    fn next_input(&mut self) -> Option<Instant> {
        self.bench.as_ref().and_then(sake::host::bench::Driver::next_input)
    }
}

impl Console for JsHost {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<(), StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        if matches!(stream, Stream::Out)
            && let Some(bench) = self.bench.as_mut()
        {
            bench.write(Instant::from_nanos(imports::now()), bytes);
        }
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
        self.bench.as_ref().is_some_and(sake::host::bench::Driver::ended)
    }
}

/// 移し方の番号 (node/sake.mjs の relocate): 1 写す、2 先に在るファイルを置き換える。
///
/// # 契約
/// - 後: 写すなら 1、置き換えるなら 2 を足した番号 @test(the_movecopy_scenario_on_node_matches_windows)
#[flux_rs::sig(fn(Relocation) -> u32{v: v <= 3})]
const fn relocation_bits(how: Relocation) -> u32 {
    let copy = match how.how {
        Relocate::Move => 0,
        Relocate::Copy => 1,
    };
    copy | if how.replace { 2 } else { 0 }
}

/// 道筋の名前 (WTF-8) を 0 で区切って繋いだバイト (JavaScript の `names` が分ける)。名前は 0 を含まない
/// (ゲストの文字列の終わりの 0 は名前に入らず、`resolve` は制御文字の名前を拒む)。
///
/// # 契約
/// - 後: 各々の名前の WTF-8 のバイトを 0 で繋いだ並び @test(the_findfile_scenario_on_node_matches_windows)
///
/// 篩型で絞らない: 道筋はどの長さでも (繋ぐだけ)
#[flux_rs::spec(fn(&HostPath) -> Vec<u8>)]
fn joined(path: &HostPath) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (at, part) in path.parts().iter().enumerate() {
        if at > 0 {
            bytes.push(0);
        }
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes
}

/// JavaScript の書いた並び (各々、名前の WTF-8 の長さ u32、名前、種類 u8 (0 ファイル、1 ディレクトリ)、長さ u64) を読む。
///
/// # 契約
/// - 拒む: 途中で切れた並び、WTF-8 でない名前、知らない種類は `None`
/// - 後: 並びの順の名前と種類 @test(the_findfile_scenario_on_node_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<Listed>>)]
fn parse_listing(bytes: &[u8]) -> Option<Vec<Listed>> {
    let mut listed = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, after) = rest.split_first_chunk::<4>()?;
        let len = usize::try_from(u32::from_le_bytes(*len)).ok()?;
        let (name, after) = after.split_at_checked(len)?;
        let (kind, after) = after.split_first()?;
        let (size, after) = after.split_first_chunk::<8>()?;
        let name = Wtf8::from_bytes(name.to_vec())?;
        let kind = match kind {
            0 => ListedKind::File { len: u64::from_le_bytes(*size) },
            1 => ListedKind::Directory,
            _ => return None,
        };
        listed.push(Listed { name, kind });
        rest = after;
    }
    Some(listed)
}
