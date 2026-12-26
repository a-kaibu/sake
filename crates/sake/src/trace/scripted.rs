//! 記録の応答から作る台本のホスト。[`super::minimize`] が使う。
//!
//! 時刻は 0 から始まる仮想の時刻で、ランタイムが待つときにだけ進む。転送は受けた時刻に
//! 終端し、一度だけ通知する。ファイルを開いた結果、転送の結果、コンソールへの書き込みの
//! 結果は、同じ要求に対する記録の応答を返す。記録に無い要求を受けたら、それを覚えて実行を
//! 止める (その実行は縮めた記録にしない)。

use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{Instant, InstanceId, IoId, IoOutcome};

use super::recorder::ticket_key;
use super::{Event, IoKey, Polled};
use crate::guest::host_len;
use crate::host::{FileIdentity, Browser, Page, Change, Clock, WallClock, Work, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, Listed, OpenHow, Pending, Opened, Ready, Relocation, Sound, Speaker, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};

/// 縮め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 短い転送の続きを一つの転送にまとめ、全ての転送を受けた時刻に終端させる。
    Merged,
    /// 転送は記録の通りに分け、受けた時刻に終端させる。
    Immediate,
}

impl Shape {
    /// 試す順。
    pub const ALL: [Shape; 2] = [Shape::Merged, Shape::Immediate];
}

/// 記録した一つの転送。
#[derive(Debug)]
struct Part {
    part: u32,
    transfer: Transfer,
    /// 記録の最初の終端。
    finished: Option<Polled>,
}

/// 台本のホスト。
#[derive(Debug)]
pub struct Scripted {
    shape: Shape,
    now: Instant,
    opens: Vec<(HostPath, OpenHow, Result<Opened, StorageError>)>,
    changes: Vec<(HostPath, Change, Result<(), StorageError>)>,
    relocations: Vec<(HostPath, HostPath, Relocation, Result<u64, StorageError>)>,
    lists: Vec<(HostPath, Result<Vec<Listed>, StorageError>)>,
    linked: Vec<(HostPath, HostPath, Result<(), StorageError>)>,
    identified: Vec<(HostPath, Result<Option<FileIdentity>, StorageError>)>,
    writes: Vec<(Stream, Vec<u8>, Result<Written, StorageError>)>,
    parts: BTreeMap<IoKey, Vec<Part>>,
    ready: VecDeque<Finished>,
    /// 記録で届いた入力と、届いた時刻 (届いた順)。
    inputs: Pending,
    missing: Option<String>,
    /// 記録の実行の識別 (台本の転送は記録の識別で引く)。
    instance: u64,
    /// 記録でホストが実行を止めたなら、それまでに実行した命令の数。
    halt_after: Option<u64>,
    /// 実行した命令の数。
    ran: u64,
    /// 記録の壁時計の応答 (記録の順)。尽きたら最後の応答を返す。
    walls: VecDeque<WallClock>,
    /// 最後に返した壁時計。
    wall: WallClock,
}

impl Scripted {
    /// `events` の応答を台本にする。
    ///
    /// # 契約
    /// - 後: 記録の開く・書く答え、要求ごとの転送とその最初の終端、入力、壁時計の読みを起きた順に台本にし、最初の止めた答えまでの命令の数を覚える。時刻は 0 から @test(any_recorded_run_replays_the_same)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    pub fn new(events: &[Event], shape: Shape) -> Scripted {
        let mut opens = Vec::new();
        let mut changes = Vec::new();
        let mut relocations = Vec::new();
        let mut lists = Vec::new();
        let (mut linked, mut identified) = (Vec::new(), Vec::new());
        let mut writes = Vec::new();
        let mut parts: BTreeMap<IoKey, Vec<Part>> = BTreeMap::new();
        let mut inputs = Pending::default();
        let mut instance = 0;
        let mut halt_after = None;
        let mut ran = 0u64;
        let mut walls = VecDeque::new();
        for event in events {
            match event {
                Event::Begin { instance: at } => instance = *at,
                Event::Halted => {
                    halt_after.get_or_insert(ran);
                }
                Event::Ran { work } => ran = ran.saturating_add(work.steps),
                Event::Open { path, how, result } => opens.push((path.clone(), *how, *result)),
                Event::Change { path, change, result } => changes.push((path.clone(), *change, *result)),
                Event::Relocate { from, to, how, result } => relocations.push((from.clone(), to.clone(), *how, *result)),
                Event::Link { existing, name, result } => linked.push((existing.clone(), name.clone(), *result)),
                Event::Identify { path, result } => identified.push((path.clone(), *result)),
                Event::List { path, result } => lists.push((path.clone(), result.clone())),
                Event::Write { stream, bytes, result } => writes.push((*stream, bytes.clone(), *result)),
                Event::Submit { ticket, transfer, .. } => {
                    parts.entry(ticket.io).or_default().push(Part { part: ticket.part, transfer: transfer.clone(), finished: None });
                }
                Event::Poll { finished: Some(polled), .. } => {
                    let part = parts.get_mut(&polled.ticket.io).and_then(|parts| parts.iter_mut().find(|part| part.part == polled.ticket.part));
                    if let Some(part) = part
                        && part.finished.is_none()
                    {
                        part.finished = Some(polled.clone());
                    }
                }
                Event::Input { now, event: Some(input) } => inputs.add(*now, input.clone()),
                Event::Poll { finished: None, .. }
                | Event::Input { event: None, .. }
                | Event::NextInput { .. }
                | Event::Close { .. }
                | Event::Cancel { .. }
                | Event::NextReady { .. }
                | Event::Await { .. }
                | Event::Now { .. }
                | Event::Sleep { .. }
                | Event::Frame(_)
                | Event::Border(_)
                | Event::Sound(_)
                | Event::Page(_) => {}
                Event::Wall { at } => walls.push_back(*at),
            }
        }
        Scripted { shape, now: Instant::ZERO, opens, changes, relocations, lists, linked, identified, writes, parts, ready: VecDeque::new(), inputs, missing: None, instance, halt_after, ran: 0, walls, wall: WallClock { utc: WallClock::EPOCH_1970, bias: 0 } }
    }

    /// 記録に無かった最初の要求。
    ///
    /// # 契約
    /// - 拒む: 全ての要求が記録にあれば `None`
    /// - 後: 記録に無かった最初の要求の説明 @test(a_removed_event_is_found)
    #[must_use]
    pub fn missing(&self) -> Option<&str> {
        self.missing.as_deref()
    }

    /// まだ無ければ、記録に無かった最初の要求として覚える。二つ目からは覚えない。
    fn miss(&mut self, request: String) {
        if self.missing.is_none() {
            self.missing = Some(request);
        }
    }

    /// `ticket` の転送 `transfer` への応答。まとめるなら、要求の最初の転送に、続きの転送の
    /// うち読み書きが進んだものと、最初に進まなかった (失敗・取消) ものを合わせて答える。
    /// 続きは、それまでに運んだバイト数の後の続き ([`Transfer::after`]) でなければならない
    /// (でなければまとめない)。読んだ内容は読み出しの続きだけが運び、書き込みの終端は内容を
    /// 持たない。
    fn answer(&self, ticket: Ticket, transfer: &Transfer) -> Option<(IoOutcome, Vec<u8>)> {
        let key = ticket_key(ticket);
        let parts = self.parts.get(&key.io)?;
        let merge = self.shape == Shape::Merged;
        let found = parts.iter().position(|part| (part.part == key.part || (merge && key.part > 0)) && part.transfer == *transfer)?;
        let first = parts.get(found)?;
        if !merge || key.part > 0 {
            let polled = first.finished.as_ref()?;
            return Some((polled.outcome, polled.data.clone()));
        }
        let mut done = 0u64;
        let mut data = Vec::new();
        let reads = matches!(transfer, Transfer::Read { .. });
        for part in parts.get(found..)? {
            if part.transfer != transfer.after(done)? {
                return None;
            }
            let polled = part.finished.as_ref()?;
            match polled.outcome {
                IoOutcome::Done { transferred: 0 } => break,
                IoOutcome::Done { transferred } if reads => {
                    data.extend_from_slice(polled.data.get(..host_len(u32::try_from(transferred).ok()?))?);
                    done = done.checked_add(transferred)?;
                }
                IoOutcome::Done { transferred } => {
                    if !polled.data.is_empty() {
                        return None;
                    }
                    done = done.checked_add(transferred)?;
                }
                IoOutcome::Failed { error, transferred } => {
                    data.extend_from_slice(&polled.data);
                    return Some((IoOutcome::Failed { error, transferred: done.checked_add(transferred)? }, data));
                }
                IoOutcome::Cancelled { transferred } => {
                    data.extend_from_slice(&polled.data);
                    return Some((IoOutcome::Cancelled { transferred: done.checked_add(transferred)? }, data));
                }
            }
        }
        Some((IoOutcome::Done { transferred: done }, data))
    }
}

impl Namespace for Scripted {
    /// # 契約
    /// - 拒む: 記録に無い開き方なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と開き方の最初の記録を台本から外し、その答えを返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.missing, self.opens
    /// - 失敗: 変えうる self.missing, self.opens — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える @test(a_removed_event_is_found)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.opens.iter().position(|(p, h, _)| p == path && *h == how)
        {
            let (_, _, result) = self.opens.remove(at);
            return result;
        }
        self.miss(format!("open {path:?} {how:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い変更なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と変更の最初の記録を台本から外し、その答えを返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 変える: self.missing, self.changes
    /// - 失敗: 変えうる self.missing, self.changes — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.changes.iter().position(|(p, c, _)| p == path && *c == change)
        {
            let (_, _, result) = self.changes.remove(at);
            return result;
        }
        self.miss(format!("change {path:?} {change:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い移し方なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋と移し方の最初の記録を台本から外し、その答えを返す @test(a_relocation_is_recorded_and_replayed)
    /// - 変える: self.missing, self.relocations
    /// - 失敗: 変えうる self.missing, self.relocations — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.relocations.iter().position(|(f, t, h, _)| f == from && t == to && *h == how)
        {
            let (_, _, _, result) = self.relocations.remove(at);
            return result;
        }
        self.miss(format!("relocate {from:?} {to:?} {how:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無いリンクなら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ二つの道筋の最初の記録を台本から外し、その答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.missing, self.linked
    /// - 失敗: 変えうる self.missing, self.linked — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.linked.iter().position(|(e, n, _)| e == existing && n == name)
        {
            let (_, _, result) = self.linked.remove(at);
            return result;
        }
        self.miss(format!("link {existing:?} {name:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い見分けなら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋の最初の記録を台本から外し、その答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.missing, self.identified
    /// - 失敗: 変えうる self.missing, self.identified — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.identified.iter().position(|(p, _)| p == path)
        {
            let (_, result) = self.identified.remove(at);
            return result;
        }
        self.miss(format!("identify {path:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 拒む: 記録に無い一覧なら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ道筋の最初の記録を台本から外し、その答えを返す @test(a_listing_is_recorded_and_replayed)
    /// - 変える: self.missing, self.lists
    /// - 失敗: 変えうる self.missing, self.lists — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.lists.iter().position(|(p, _)| p == path)
        {
            let (_, result) = self.lists.remove(at);
            return result;
        }
        self.miss(format!("list {path:?}"));
        Err(StorageError::Failed)
    }

    /// # 契約
    /// - 後: 何もしない (閉じることは再生の入力に関わらない) @test(any_recorded_run_replays_the_same)
    /// - 変える: なし
    fn close(&mut self, _file: FileToken) {}
}

impl Transfers for Scripted {
    /// # 契約
    /// - 後: 食い違いがまだ無く記録に答えがあれば、その終端を取り出す列の終わりへ足す。無ければ食い違いを覚える @test(any_recorded_run_replays_the_same)
    /// - 変える: self.missing, self.ready
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        match self.answer(ticket, &transfer).filter(|_| self.missing.is_none()) {
            Some((outcome, data)) => self.ready.push_back(Finished { ticket, outcome, data }),
            None => self.miss(format!("submit {:?} {transfer:?}", ticket_key(ticket))),
        }
    }

    /// # 契約
    /// - 後: 何もしない (転送は受けた時刻に終端していて、取消より完了が先に決まっている) @test(a_cancelled_read_is_recorded_and_replayed)
    /// - 変える: なし
    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 転送は受けた時刻に終端している。取消より完了が先に決まっている。
    }

    /// # 契約
    /// - 拒む: 取り出す終端が無ければ `None`
    /// - 後: 受けた順の最初の終端を取り出す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.ready
    /// - 失敗: 何も変えない
    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.ready.pop_front()
    }

    /// # 契約
    /// - 後: 取り出す終端が無ければ `Idle`、あれば今の時刻の `At` (終端は受けた時刻に決まっていて、時刻の分からない要求は無い) @test(any_recorded_run_replays_the_same)
    /// - 変える: なし
    fn next_ready(&mut self) -> Ready {
        if self.ready.is_empty() { Ready::Idle } else { Ready::At(self.now) }
    }

    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 取り出す終端があればすぐ戻る。無ければ時刻を `until` まで進める (要求は受けた時刻に終端するので、他に待つ要求は無い) @test(any_recorded_run_replays_the_same)
    /// - 変える: self.now
    fn await_ready(&mut self, until: Option<Instant>) {
        if self.ready.is_empty()
            && let Some(until) = until
        {
            self.now = self.now.max(until);
        }
    }
}

impl Clock for Scripted {
    /// # 契約
    /// - 後: 今の時刻 (眠った分だけ進む) @test(any_recorded_run_replays_the_same)
    /// - 変える: なし
    fn now(&mut self) -> Instant {
        self.now
    }

    /// # 契約
    /// - 後: 記録した壁時計の読みを順に返す。尽きれば最後の読み (無ければ 1970 年 1 月 1 日、時差 0) を返し続ける @test(a_run_that_reads_the_wall_clock_is_recorded_and_replayed)
    /// - 変える: self.wall, self.walls
    fn wall(&mut self) -> WallClock {
        if let Some(at) = self.walls.pop_front() {
            self.wall = at;
        }
        self.wall
    }

    /// # 契約
    /// - 後: 時刻を `at` まで進める (戻さない) @test(any_recorded_run_replays_the_same)
    /// - 変える: self.now
    fn sleep_until(&mut self, at: Instant) {
        self.now = self.now.max(at);
    }

    /// # 契約
    /// - 後: 実行した命令の数を足す (u64 の上限で止まる) @test(a_halting_host_is_recorded_and_replayed)
    /// - 変える: self.ran
    fn ran(&mut self, work: Work) {
        self.ran = self.ran.saturating_add(work.steps);
    }
}

impl Input for Scripted {
    // 入力は記録で届いた時刻に届ける (台本の時刻は待つときにだけ進むので、届く時刻までは待つ)。
    /// # 契約
    /// - 拒む: `now` までに届く入力が無ければ `None`
    /// - 後: 記録した入力のうち `now` までに届く最初のもの @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self.inputs
    /// - 失敗: 何も変えない
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.inputs.take(now)
    }

    /// # 契約
    /// - 拒む: 残りの入力が無ければ `None`
    /// - 後: 次の入力の届く時刻 @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn next_input(&mut self) -> Option<Instant> {
        self.inputs.next_due()
    }
}

impl Screen for Scripted {
    // 画面はゲストへ何も返さないので、縮小の台本では捨てる。
    /// # 契約
    /// - 後: 何もしない (画面は再生の入力ではない) @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: なし
    fn frame(&mut self, _frame: Frame) {}

    // 枠もゲストへ何も返さないので捨てる。
    /// # 契約
    /// - 後: 何もしない (枠は再生の入力ではない) @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: なし
    fn border(&mut self, _border: Border) {}
}

impl Speaker for Scripted {
    // 音はゲストへ何も返さない出力で、記録にも無い (再生は音を鳴らさない)。
    /// # 契約
    /// - 後: 何もしない (音は再生の入力ではない) @test(any_recorded_run_replays_the_same)
    /// - 変える: なし
    fn sound(&mut self, _sound: Sound) {}
}

impl Browser for Scripted {
    // HTML の部品はゲストへ何も返さないので、縮小の台本では捨てる。
    /// # 契約
    /// - 後: 何もしない (HTML の部品は再生の入力ではない) @test(any_recorded_run_replays_the_same)
    /// - 変える: なし
    fn page(&mut self, _page: Page) {}
}

impl Console for Scripted {
    /// # 契約
    /// - 拒む: 記録に無い書き込みなら `Failed` (食い違いを覚える)。記録した失敗はそのまま返す
    /// - 後: 同じ流れと内容の最初の記録を台本から外し、その答えを返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.missing, self.writes
    /// - 失敗: 変えうる self.missing, self.writes — 記録した失敗の答えなら台本から外す。記録に無ければ食い違いを覚える @test(a_removed_event_is_found)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        if self.missing.is_none()
            && let Some(at) = self.writes.iter().position(|(s, b, _)| *s == stream && b == bytes)
        {
            let (_, _, result) = self.writes.remove(at);
            return result;
        }
        self.miss(format!("write {stream:?} {} バイト", bytes.len()));
        Err(StorageError::Failed)
    }
}

impl Control for Scripted {
    /// # 契約
    /// - 後: 記録した実行の番号 @test(a_run_on_a_reused_host_replays_with_the_old_completion_in_its_record)
    /// - 変える: なし
    fn begin(&mut self) -> InstanceId {
        InstanceId::new(self.instance)
    }

    // 記録でホストが止めたなら、同じ数の命令を実行したところで止める。
    /// # 契約
    /// - 後: 食い違いを見つけたか、記録で止めたときの命令の数まで実行したか @test(a_halting_host_is_recorded_and_replayed)
    /// - 変える: なし
    fn halted(&mut self) -> bool {
        self.missing.is_some() || self.halt_after.is_some_and(|after| self.ran >= after)
    }
}
