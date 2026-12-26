//! 記録だけを応答とするホスト。
//!
//! 要求を一つ受けるごとに記録の次のやり取りと比べ、同じなら記録の応答を返す。違えば、その
//! 位置を食い違いとして覚え、[`Control::halted`] で実行を止める (止まるまでの要求には何も
//! 成功させない)。食い違った後の実行の結果は使わない。
//!
//! 再利用したホストは、前の実行の要求の (取消の後に遅れた) 終端を返すことがあり、記録にも
//! 入る。実行統括はそれを、この実行の要求と取り違えずに捨て ([`crate::host::Control::begin`])、
//! 同じ時刻で取り出し直す。再生も、記録の開始の識別と違う実行の終端は照合せずに読み飛ばし、
//! 次の取り出しの記録へ進む。

use kome::{Instant, InstanceId, IoId};

use super::recorder::ticket_key;
use super::{Divergence, Event, FrameKey, IoKey, PageKey, Polled, SoundKey};
use crate::host::{FileIdentity, Browser, Page, Change, Clock, WallClock, Work, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, Sound, Speaker, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};

/// 記録を再生するホスト。
#[derive(Debug)]
pub struct Replayer {
    events: Vec<Event>,
    at: usize,
    /// 受けた要求の、記録の形から実際の ID へ。
    ios: Vec<(IoKey, IoId)>,
    /// 最後に返した時刻。
    now: Instant,
    /// 最後に返した壁時計 (記録と食い違った後もこれを返す)。
    wall: WallClock,
    /// 記録の開始 ([`Event::Begin`]) が返した、この実行の識別。
    instance: Option<u64>,
    divergence: Option<Divergence>,
}

impl Replayer {
    /// `events` を再生する。
    ///
    /// # 契約
    /// - 後: `events` の頭から再生する、食い違いの無い再生係。時刻は 0、壁時計は 1970 年 1 月 1 日、時差 0 @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn new(events: Vec<Event>) -> Replayer {
        Replayer { events, at: 0, ios: Vec::new(), now: Instant::ZERO, wall: WallClock { utc: WallClock::EPOCH_1970, bias: 0 }, instance: None, divergence: None }
    }

    /// 再生を終える。食い違いがあった、または記録が残っていれば、その位置。
    ///
    /// # 契約
    /// - 拒む: 食い違いを覚えていればそれ、記録が残っていれば残りの最初の位置 (来なかったやり取り) @test(a_removed_event_is_found)
    /// - 後: 記録を全て同じ順で使い終えた @test(any_recorded_run_replays_the_same)
    /// - 失敗: 何も変えない @test(a_removed_event_is_found)
    pub fn finish(self) -> Result<(), Divergence> {
        if let Some(divergence) = self.divergence {
            return Err(divergence);
        }
        match self.events.get(self.at) {
            Some(event) => Err(Divergence { index: self.at, expected: Some(event.clone()), got: None }),
            None => Ok(()),
        }
    }

    /// 次のやり取りが `same` なら取り出す。違えば食い違いを覚える。
    fn take(&mut self, got: impl FnOnce() -> String, same: impl FnOnce(&Event) -> bool) -> Option<Event> {
        if self.divergence.is_some() {
            return None;
        }
        match self.events.get(self.at) {
            Some(event) if same(event) => {
                self.at = self.at.saturating_add(1);
                Some(event.clone())
            }
            expected => {
                self.divergence = Some(Divergence { index: self.at, expected: expected.cloned(), got: Some(got()) });
                None
            }
        }
    }

    /// まだ無ければ、直前の記録の位置での食い違いとして覚える。
    fn diverge(&mut self, got: String) {
        if self.divergence.is_none() {
            let index = self.at.saturating_sub(1);
            self.divergence = Some(Divergence { index, expected: self.events.get(index).cloned(), got: Some(got) });
        }
    }

    /// 記録の終端を、受けた要求の ID で表す。
    fn finished(&mut self, polled: Polled) -> Option<Finished> {
        let io = self.ios.iter().find(|(key, _)| *key == polled.ticket.io).map(|(_, io)| *io);
        let Some(io) = io else {
            self.diverge(format!("受けていない要求の終端 {:?}", polled.ticket));
            return None;
        };
        Some(Finished { ticket: Ticket { io, part: polled.ticket.part }, outcome: polled.outcome, data: polled.data })
    }
}

impl Namespace for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と開き方の `Open` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_changed_answer_is_found)
    /// - 後: 次の記録が同じ道筋と開き方の `Open` なら位置を進め、記録した答えを返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗か無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let event = self.take(|| format!("open {path:?} {how:?}"), |event| matches!(event, Event::Open { path: p, how: h, .. } if p == path && *h == how));
        let Some(Event::Open { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と変更の `Change` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋と変更の `Change` なら位置を進め、記録した答えを返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let event = self.take(|| format!("change {path:?} {change:?}"), |event| matches!(event, Event::Change { path: p, change: c, .. } if p == path && *c == change));
        let Some(Event::Change { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋と移し方の `Relocate` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_relocation_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋と移し方の `Relocate` なら位置を進め、記録した答えを返す @test(a_relocation_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        let event = self.take(|| format!("relocate {from:?} {to:?} {how:?}"), |event| matches!(event, Event::Relocate { from: f, to: t, how: h, .. } if f == from && t == to && *h == how));
        let Some(Event::Relocate { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ二つの道筋の `Link` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_link_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ二つの道筋の `Link` なら位置を進め、記録した答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        let event = self.take(|| format!("link {existing:?} {name:?}"), |event| matches!(event, Event::Link { existing: e, name: n, .. } if e == existing && n == name));
        let Some(Event::Link { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋の `Identify` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_link_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋の `Identify` なら位置を進め、記録した答えを返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        let event = self.take(|| format!("identify {path:?}"), |event| matches!(event, Event::Identify { path: p, .. } if p == path));
        let Some(Event::Identify { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ道筋の `List` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_listing_is_recorded_and_replayed)
    /// - 後: 次の記録が同じ道筋の `List` なら位置を進め、記録した答えを返す @test(a_listing_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗なら位置を進める。食い違えばそれを覚える
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let event = self.take(|| format!("list {path:?}"), |event| matches!(event, Event::List { path: p, .. } if p == path));
        let Some(Event::List { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    /// # 契約
    /// - 後: 次の記録が同じファイルの `Close` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    fn close(&mut self, file: FileToken) {
        self.take(|| format!("close {file:?}"), |event| matches!(event, Event::Close { file: f } if *f == file));
    }
}

impl Transfers for Replayer {
    /// # 契約
    /// - 後: 次の記録が同じ要求・転送・時刻の `Submit` なら位置を進め、記録の要求の識別と受けた要求の ID の対応を (初めてなら) 覚える。違えば食い違いを覚えて何も覚えない @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence, self.ios
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        let key = ticket_key(ticket);
        let same = |event: &Event| matches!(event, Event::Submit { ticket: t, transfer: d, now: n } if *t == key && *d == transfer && *n == now);
        if self.take(|| format!("submit {key:?} {transfer:?} {now:?}"), same).is_some() && !self.ios.iter().any(|(known, _)| *known == key.io) {
            self.ios.push((key.io, ticket.io));
        }
    }

    /// # 契約
    /// - 後: 次の記録が同じ要求と時刻の `Cancel` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(a_cancelled_read_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence
    fn cancel(&mut self, io: IoId, now: Instant) {
        let key = IoKey::of(io);
        self.take(|| format!("cancel {key:?} {now:?}"), |event| matches!(event, Event::Cancel { io: i, now: n } if *i == key && *n == now));
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ時刻の `Poll` でないか、記録の答えが無いか、受けていない要求の終端なら `None` (無い答えの他は食い違いを覚える)
    /// - 後: 同じ時刻の `Poll` を進め、前の実行の要求の終端は読み飛ばして、この実行の要求の終端を返す @test(a_run_on_a_reused_host_replays_with_the_old_completion_in_its_record)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn poll(&mut self, now: Instant) -> Option<Finished> {
        loop {
            let event = self.take(|| format!("poll {now:?}"), |event| matches!(event, Event::Poll { now: n, .. } if *n == now));
            let Some(Event::Poll { finished: Some(polled), .. }) = event else { return None };
            if Some(polled.ticket.io.issuer) == self.instance {
                return self.finished(polled);
            }
            // 前の実行の要求の終端。実行統括は捨てて同じ時刻で取り出し直すので、次の記録へ進む。
        }
    }

    /// # 契約
    /// - 後: 次の記録が`NextReady` なら位置を進め、記録した答えを返す @test(any_recorded_run_replays_the_same)。違えば食い違いを覚えて `Idle` を返す @test(a_removed_event_is_found)
    /// - 変える: self.at, self.divergence
    fn next_ready(&mut self) -> Ready {
        let event = self.take(|| "next_ready".to_owned(), |event| matches!(event, Event::NextReady { .. }));
        let Some(Event::NextReady { ready }) = event else { return Ready::Idle };
        ready
    }

    /// # 契約
    /// - 後: 次の記録が同じ限りの `Await` なら位置を進める。違えば食い違いを覚える @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    fn await_ready(&mut self, until: Option<Instant>) {
        self.take(|| format!("await_ready {until:?}"), |event| matches!(event, Event::Await { until: u } if *u == until));
    }
}

impl Clock for Replayer {
    /// # 契約
    /// - 後: 次の記録が`Now` なら位置を進め、記録した時刻を今の時刻にして返す。違えば食い違いを覚えて前の時刻を返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence, self.now
    fn now(&mut self) -> Instant {
        if let Some(Event::Now { at }) = self.take(|| "now".to_owned(), |event| matches!(event, Event::Now { .. })) {
            self.now = at;
        }
        self.now
    }

    /// # 契約
    /// - 後: 次の記録が`Wall` なら位置を進め、記録した壁時計を今の読みにして返す。違えば食い違いを覚えて前の読みを返す @test(a_run_that_reads_the_wall_clock_is_recorded_and_replayed)
    /// - 変える: self.at, self.divergence, self.wall
    fn wall(&mut self) -> WallClock {
        if let Some(Event::Wall { at }) = self.take(|| "wall".to_owned(), |event| matches!(event, Event::Wall { .. })) {
            self.wall = at;
        }
        self.wall
    }

    /// # 契約
    /// - 後: 次の記録が同じ時刻の `Sleep` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    fn sleep_until(&mut self, at: Instant) {
        self.take(|| format!("sleep_until {at:?}"), |event| matches!(event, Event::Sleep { at: a } if *a == at));
    }

    /// # 契約
    /// - 後: 次の記録が同じ仕事の `Ran` なら位置を進め、何も返さない。違えば食い違いを覚えて何もしない @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    fn ran(&mut self, work: Work) {
        self.take(|| format!("ran {} {}", work.steps, work.pixels), |event| matches!(event, Event::Ran { work: recorded } if *recorded == work));
    }
}

impl Input for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ時刻の `Input` でないか、記録の答えが無ければ `None` (前者は食い違いを覚える)
    /// - 後: 次の記録が同じ時刻の `Input` なら位置を進め、記録した入力を返す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗か無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        let event = self.take(|| format!("input {now:?}"), |event| matches!(event, Event::Input { now: n, .. } if *n == now));
        let Some(Event::Input { event, .. }) = event else { return None };
        event
    }

    /// # 契約
    /// - 拒む: 次の記録が`NextInput` でないか、記録の答えが無ければ `None` (前者は食い違いを覚える)
    /// - 後: 次の記録が`NextInput` なら位置を進め、記録した時刻を返す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗か無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    fn next_input(&mut self) -> Option<Instant> {
        let event = self.take(|| "next_input".to_owned(), |event| matches!(event, Event::NextInput { .. }));
        let Some(Event::NextInput { at }) = event else { return None };
        at
    }
}

impl Screen for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ画面 (位置・大きさ・時刻・画素の SHA-256) の `Frame` でなければ、食い違いを覚える @test(a_changed_frame_or_sound_is_found)
    /// - 後: 次の記録が同じ画面なら位置を進める @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.divergence — 最初の食い違いを覚える
    fn frame(&mut self, frame: Frame) {
        let key = Event::Frame(FrameKey::of(&frame));
        self.take(|| format!("{key:?}"), |event| *event == key);
    }

    /// # 契約
    /// - 拒む: 次の記録が同じ枠の `Border` でなければ、食い違いを覚える @test(a_changed_frame_or_sound_is_found)
    /// - 後: 次の記録が同じ枠なら位置を進める @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.divergence — 最初の食い違いを覚える
    fn border(&mut self, border: Border) {
        let key = Event::Border(FrameKey::of_border(&border));
        self.take(|| format!("{key:?}"), |event| *event == key);
    }
}

impl Speaker for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ音 (流れ・時刻・PCM の SHA-256) の `Sound` でなければ、食い違いを覚える @test(a_changed_frame_or_sound_is_found)
    /// - 後: 次の記録が同じ音なら位置を進める @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.divergence — 最初の食い違いを覚える
    fn sound(&mut self, sound: Sound) {
        let key = Event::Sound(SoundKey::of(&sound));
        self.take(|| format!("{key:?}"), |event| *event == key);
    }
}

impl Browser for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ HTML の部品の変化 (部品・場所・時刻・文書の SHA-256) の `Page` でなければ、食い違いを覚える @test(a_changed_page_is_found)
    /// - 後: 次の記録が同じ変化なら位置を進める @test(a_changed_page_is_found)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.divergence — 最初の食い違いを覚える
    fn page(&mut self, page: Page) {
        let key = Event::Page(PageKey::of(&page));
        self.take(|| format!("{key:?}"), |event| *event == key);
    }
}

impl Console for Replayer {
    /// # 契約
    /// - 拒む: 次の記録が同じ流れと内容の `Write` でなければ `Failed` (食い違いを覚える)。記録した失敗はそのまま返す @test(a_changed_answer_is_found)
    /// - 後: 次の記録が同じ流れと内容の `Write` なら位置を進め、記録した答えを返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.at, self.divergence
    /// - 失敗: 変えうる self.at, self.divergence — 記録した失敗か無いという答えなら位置を進める。食い違えばそれを覚える @test(a_removed_event_is_found)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        let event = self.take(|| format!("write {stream:?} {} バイト", bytes.len()), |event| matches!(event, Event::Write { stream: s, bytes: b, .. } if *s == stream && b == bytes));
        let Some(Event::Write { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }
}

impl Control for Replayer {
    /// # 契約
    /// - 後: 次の記録が`Begin` なら位置を進め、記録した実行の番号を覚えて返す。違えば食い違いを覚えて0 を返す (実行は次の判断で止まる) @test(a_run_on_a_reused_host_replays_with_the_old_completion_in_its_record)
    /// - 変える: self.at, self.divergence, self.instance
    fn begin(&mut self) -> InstanceId {
        let event = self.take(|| "begin".to_owned(), |event| matches!(event, Event::Begin { .. }));
        // 食い違ったら、どの識別でも実行は次の判断で止まる (halted)。
        let Some(Event::Begin { instance }) = event else { return InstanceId::new(0) };
        self.instance = Some(instance);
        InstanceId::new(instance)
    }

    /// # 契約
    /// - 後: 食い違っていれば止める。次の記録が `Halted` なら位置を進めて止める。他は続ける @test(a_halting_host_is_recorded_and_replayed)
    /// - 変える: self.at
    fn halted(&mut self) -> bool {
        if self.divergence.is_some() {
            return true;
        }
        if matches!(self.events.get(self.at), Some(Event::Halted)) {
            self.at = self.at.saturating_add(1);
            return true;
        }
        false
    }
}
