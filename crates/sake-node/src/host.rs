//! JavaScript の関数の上の [`sake::host::Host`]。振る舞いは sake-host-native の `NativeHost`
//! と同じ: 記憶域の根のディレクトリは JavaScript が決め、要求は受けた時点で終端する。

use std::collections::VecDeque;

use kome::{HostError, Instant, InstanceId, IoId, IoOutcome};
use sake::text::Wtf8;
use sake::host::{FileIdentity, await_settled, Browser, Page, Change, Clock, WallClock, Work, Console, Control, Create, Resume, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Opened, Ready, Relocate, Relocation, Sound, Speaker, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};

use sake::host::bench::Driver;
use sake::host::scenes::Scenes;
use sake::host::virtual_time::VirtualTime;
use sake_linux::input;

use sake_num::{Absent, OrAbsent as _};
use crate::imports;

/// JavaScript の上のホスト。
#[derive(Debug, Default)]
pub struct JsHost {
    finished: VecDeque<Finished>,
    runs: Runs,
    device: Device,
    clock: Shifted,
}

/// JavaScript の単調な時計の `since` に時刻 `from` を指し、そこから同じ速さで進む時計。初めは JavaScript の時計そのもの。
#[derive(Clone, Copy, Debug, Default)]
struct Shifted {
    since: u64,
    from: u64,
}

impl Shifted {
    /// 今の時刻。
    fn now(self) -> Instant {
        Instant::from_nanos(imports::now().saturating_sub(self.since).saturating_add(self.from))
    }

    /// 時刻 `at` まで眠る。
    fn sleep_until(self, at: Instant) {
        imports::sleep_until(at.nanos().saturating_sub(self.from).saturating_add(self.since));
    }
}

/// 入力の機器。
#[derive(Debug, Default)]
enum Device {
    /// 無い。
    #[default]
    Absent,
    /// ベンチの台本の駆動 (node/run.mjs の --bench)。
    Bench(Driver),
    /// 体験版の場面の台本の駆動 (node/stage.mjs)。台本の期限は仮想の時刻なので、時計も仮想にする (実時間では待たない)。
    Scenes(Box<Scenes>, VirtualTime),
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
    pub const fn new(bytes: Vec<u8>) -> JsInput {
        JsInput { bytes, at: 0 }
    }
}

impl input::Input for JsInput {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        Ok(self.bytes.get(self.at..).absent(Absent::PastEnd, &[]))
    }

    fn wait(&mut self, _limit: Option<input::Span>) -> Result<input::Arrival, StorageError> {
        Ok(if self.at < self.bytes.len() { input::Arrival::Bytes } else { input::Arrival::Ended })
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(true)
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
const fn how_bits(how: OpenHow) -> u32 {
    let create = match how.create {
        Create::Never => 0,
        Create::IfMissing => 8,
        Create::New => 16,
    };
    (if how.read { 1 } else { 0 }) | (if how.write { 2 } else { 0 }) | (if how.truncate { 4 } else { 0 }) | create
}

/// JavaScript の失敗の番号を戻す。知らない番号は止める失敗にする。
fn storage_error(code: i64) -> StorageError {
    u32::try_from(code).ok().and_then(|code| StorageError::from_code(HostError::new(code))).absent(Absent::NotFound, StorageError::Failed)
}

impl JsHost {
    /// ベンチの台本の駆動 ([`sake::host::bench::Driver`]) を入力の機器にしたホスト。
    ///
    /// # 契約
    /// - 後: ゲストの書く `BENCH-WAIT` の行に答えてクリックを入力として返すホスト @test(the_node_bench_driver_clicks_through_a_wait)
    #[must_use]
    pub fn with_bench() -> JsHost {
        JsHost { device: Device::Bench(Driver::default()), ..JsHost::default() }
    }

    /// 体験版の場面の台本の駆動 `scenes` を入力の機器にし、時計を仮想の時刻 ([`VirtualTime`]) にしたホスト。
    ///
    /// # 契約
    /// - 後: 見せた画面を `scenes` に渡し、その操作を入力として返し、台本が終われば止まるホスト。時刻は 0 から、した仕事と眠りでだけ進む @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    #[must_use]
    pub fn with_scenes(scenes: Scenes) -> JsHost {
        JsHost { device: Device::Scenes(Box::new(scenes), VirtualTime::ZERO), ..JsHost::default() }
    }

    /// 場面の台本の駆動。
    ///
    /// # 契約
    /// - 拒む: 入力の機器が場面の台本でなければ `None`
    /// - 後: 場面の台本の駆動 @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    #[must_use]
    pub const fn scenes(&self) -> Option<&Scenes> {
        match &self.device {
            Device::Scenes(scenes, _) => Some(scenes),
            Device::Absent | Device::Bench(_) => None,
        }
    }

    /// 今の時刻。
    ///
    /// # 契約
    /// - 後: 場面の台本なら仮想の時刻、他は JavaScript の単調な時計 (続きの実行なら、保存した時刻から進む) @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    fn time(&self) -> Instant {
        match &self.device {
            Device::Scenes(_, time) => time.now(),
            Device::Absent | Device::Bench(_) => self.clock.now(),
        }
    }

    /// 読み出しなら (読んだバイト数, 読んだバイト)、書き込みなら (書いたバイト数, 空)、長さを変える要求なら (0, 空)。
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
        let (token, existed, len, linked) = imports::open(&joined, how_bits(how)).map_err(|code| storage_error(i64::from(code)))?;
        Ok(Opened { file: FileToken(token), existed, len, linked })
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

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        imports::hard_link(&joined(existing), &joined(name)).map_err(|code| storage_error(i64::from(code)))
    }

    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        imports::identify(&joined(path)).map_err(|code| storage_error(i64::from(code)))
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
        let ready = self.next_ready();
        await_settled(self, ready, until);
    }
}

impl Clock for JsHost {
    fn now(&mut self) -> Instant {
        self.time()
    }

    fn wall(&mut self) -> WallClock {
        if let Device::Scenes(_, time) = &self.device {
            return time.wall();
        }
        let (utc, bias) = imports::wall();
        WallClock { utc, bias }
    }

    fn sleep_until(&mut self, at: Instant) {
        match &mut self.device {
            Device::Scenes(_, time) => *time = time.slept(at),
            Device::Absent | Device::Bench(_) => self.clock.sleep_until(at),
        }
    }

    fn ran(&mut self, work: Work) {
        if let Device::Scenes(_, time) = &mut self.device {
            *time = time.worked(work);
        }
    }
}

impl Screen for JsHost {
    // Node の実行は画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの振る舞いは
    // 変わらない。ベンチの駆動にはクライアントの左上を、場面の台本の駆動には画面を伝える。
    fn frame(&mut self, frame: Frame) {
        match &mut self.device {
            Device::Bench(bench) => bench.frame(&frame),
            Device::Scenes(scenes, _) => scenes.frame(frame),
            Device::Absent => {}
        }
    }

    // ベンチの駆動はクライアントの左上だけを要るので、枠を伝えるのは場面の台本の駆動だけ。
    fn border(&mut self, border: Border) {
        match &mut self.device {
            Device::Scenes(scenes, _) => scenes.border(border),
            Device::Bench(_) | Device::Absent => {}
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
    // Node の試験のホストの入力の機器は台本の駆動だけ (ブラウザの入力は公開 API の接続で作る、段階 D1)。
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        match &mut self.device {
            Device::Bench(bench) => bench.input(now),
            Device::Scenes(scenes, _) => scenes.input(now),
            Device::Absent => None,
        }
    }

    fn next_input(&mut self) -> Option<Instant> {
        match &self.device {
            Device::Bench(bench) => bench.next_input(),
            Device::Scenes(scenes, _) => scenes.next_input(),
            Device::Absent => None,
        }
    }
}

impl Console for JsHost {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        if matches!(stream, Stream::Out)
            && let Device::Bench(bench) = &mut self.device
        {
            bench.write(self.clock.now(), bytes);
        }
        let number = match stream {
            Stream::Out => 0,
            Stream::Err => 1,
        };
        if imports::console(number, bytes) == 0 { Ok(Written::All) } else { Err(StorageError::Failed) }
    }
}

impl Control for JsHost {
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    fn halted(&mut self) -> bool {
        match &self.device {
            Device::Bench(bench) => bench.ended(),
            Device::Scenes(scenes, _) => scenes.ended(),
            Device::Absent => false,
        }
    }
}

impl Resume for JsHost {
    /// # 契約
    /// - 後: 時計は `at` から進み (場面の台本の仮想の時計なら `at` を指し)、識別は `after` より大きい @test(a_run_saved_on_node_goes_on_in_another_process)
    /// - 変える: self
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId {
        match &mut self.device {
            Device::Scenes(_, time) => *time = VirtualTime::ZERO.slept(at),
            Device::Absent | Device::Bench(_) => self.clock = Shifted { since: imports::now(), from: at.nanos() },
        }
        self.runs.after(after)
    }
}

/// 移し方の番号 (node/sake.mjs の relocate): 1 写す、2 先に在るファイルを置き換える、4 中身を 0 にして写す。
///
/// # 契約
/// - 後: 写すなら 1、0 で埋めて写すなら 5、置き換えるなら 2 を足した番号 @test(the_movecopy_scenario_on_node_matches_windows)
#[flux_rs::sig(fn(Relocation) -> u32{v: v <= 7})]
const fn relocation_bits(how: Relocation) -> u32 {
    let copy = match how.how {
        Relocate::Move => 0,
        Relocate::Copy => 1,
        Relocate::Reserve => 5,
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
