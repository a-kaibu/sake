//! 記録の応答から作る台本のホスト。[`super::minimize`] が使う。
//!
//! 時刻は 0 から始まる仮想の時刻で、ランタイムが待つときにだけ進む。転送は受けた時刻に
//! 終端し、一度だけ通知する。ファイルを開いた結果、転送の結果、コンソールへの書き込みの
//! 結果は、同じ要求に対する記録の応答を返す。記録に無い要求を受けたら、それを覚えて実行を
//! 止める (その実行は縮めた記録にしない)。

use std::collections::{BTreeMap, VecDeque};

use kome::{Instant, InstanceId, IoId, IoOutcome};

use super::recorder::ticket_key;
use super::{Event, IoKey, Polled};
use crate::guest::host_len;
use crate::host::{Clock, WallClock, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Pending, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};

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
    writes: Vec<(Stream, Vec<u8>, Result<(), StorageError>)>,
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
    #[must_use]
    pub fn new(events: &[Event], shape: Shape) -> Scripted {
        let mut opens = Vec::new();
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
                Event::Ran { steps } => ran = ran.saturating_add(*steps),
                Event::Open { path, how, result } => opens.push((path.clone(), *how, *result)),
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
                | Event::Now { .. }
                | Event::Sleep { .. } => {}
                Event::Wall { at } => walls.push_back(*at),
            }
        }
        Scripted { shape, now: Instant::ZERO, opens, writes, parts, ready: VecDeque::new(), inputs, missing: None, instance, halt_after, ran: 0, walls, wall: WallClock { utc: WallClock::EPOCH_1970, bias: 0 } }
    }

    /// 記録に無かった最初の要求。
    #[must_use]
    pub fn missing(&self) -> Option<&str> {
        self.missing.as_deref()
    }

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

impl Storage for Scripted {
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

    fn close(&mut self, _file: FileToken) {}

    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        match self.answer(ticket, &transfer).filter(|_| self.missing.is_none()) {
            Some((outcome, data)) => self.ready.push_back(Finished { ticket, outcome, data }),
            None => self.miss(format!("submit {:?} {transfer:?}", ticket_key(ticket))),
        }
    }

    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 転送は受けた時刻に終端している。取消より完了が先に決まっている。
    }

    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.ready.pop_front()
    }

    fn next_ready(&mut self) -> Option<Instant> {
        if self.ready.is_empty() { None } else { Some(self.now) }
    }
}

impl Clock for Scripted {
    fn now(&mut self) -> Instant {
        self.now
    }

    fn wall(&mut self) -> WallClock {
        if let Some(at) = self.walls.pop_front() {
            self.wall = at;
        }
        self.wall
    }

    fn sleep_until(&mut self, at: Instant) {
        self.now = self.now.max(at);
    }

    fn ran(&mut self, steps: u64) {
        self.ran = self.ran.saturating_add(steps);
    }
}

impl Input for Scripted {
    // 入力は記録で届いた時刻に届ける (台本の時刻は待つときにだけ進むので、届く時刻までは待つ)。
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.inputs.take(now)
    }

    fn next_input(&mut self) -> Option<Instant> {
        self.inputs.next_due()
    }
}

impl Screen for Scripted {
    // 画面はゲストへ何も返さないので、縮小の台本では捨てる。
    fn frame(&mut self, _frame: Frame) {}
}

impl Speaker for Scripted {
    // 音はゲストへ何も返さない出力で、記録にも無い (再生は音を鳴らさない)。
    fn sound(&mut self, _sound: Sound) {}
}

impl Console for Scripted {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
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
    fn begin(&mut self) -> InstanceId {
        InstanceId::new(self.instance)
    }

    // 記録でホストが止めたなら、同じ数の命令を実行したところで止める。
    fn halted(&mut self) -> bool {
        self.missing.is_some() || self.halt_after.is_some_and(|after| self.ran >= after)
    }
}
