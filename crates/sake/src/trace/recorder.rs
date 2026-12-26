//! 任意のホストを包み、やり取りを全て記録する。

use kome::{Instant, InstanceId, IoId};

use super::{Event, FrameKey, IoKey, PageKey, Polled, SoundKey, TicketKey};
use crate::host::{FileIdentity, Browser, Page, Change, Clock, WallClock, Work, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, Sound, Speaker, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};

/// やり取りを記録するホスト。応答は包んだホストのものをそのまま返す。
#[derive(Debug)]
pub struct Recorder<H> {
    host: H,
    events: Vec<Event>,
}

impl<H> Recorder<H> {
    /// `host` を包む。
    ///
    /// # 契約
    /// - 後: `host` を包み、記録が空の記録係 @test(any_recorded_run_replays_the_same)
    pub const fn new(host: H) -> Recorder<H> {
        Recorder { host, events: Vec::new() }
    }

    /// 包んだホストと、記録したやり取りの列。
    ///
    /// # 契約
    /// - 後: 包んだホストと、やり取りを起きた順に並べた記録 @test(any_recorded_run_replays_the_same)
    pub fn into_parts(self) -> (H, Vec<Event>) {
        (self.host, self.events)
    }
}

/// 転送の識別の記録の形。
pub(super) const fn ticket_key(ticket: Ticket) -> TicketKey {
    TicketKey { io: IoKey::of(ticket.io), part: ticket.part }
}

impl<H: Namespace> Namespace for Recorder<H> {
    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで開き、その答え (失敗も) を道筋と開き方と共に記録して返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let result = self.host.open(path, how);
        self.events.push(Event::Open { path: path.clone(), how, result });
        result
    }

    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで変え、その答え (失敗も) を道筋と変更と共に記録して返す @test(a_directory_change_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let result = self.host.change(path, change);
        self.events.push(Event::Change { path: path.clone(), change, result });
        result
    }

    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで移すか写し、その答え (失敗も) を道筋と移し方と共に記録して返す @test(a_relocation_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        let result = self.host.relocate(from, to, how);
        self.events.push(Event::Relocate { from: from.clone(), to: to.clone(), how, result });
        result
    }

    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで名前を足し、その答え (失敗も) を二つの道筋と共に記録して返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        let result = self.host.link(existing, name);
        self.events.push(Event::Link { existing: existing.clone(), name: name.clone(), result });
        result
    }

    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで見分け、その答え (失敗も) を道筋と共に記録して返す @test(a_link_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        let result = self.host.identify(path);
        self.events.push(Event::Identify { path: path.clone(), result });
        result
    }

    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストで並べ、その答え (失敗も) を道筋と共に記録して返す @test(a_listing_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let result = self.host.list(path);
        self.events.push(Event::List { path: path.clone(), result: result.clone() });
        result
    }

    /// # 契約
    /// - 後: 包んだホストで閉じてから、`Close` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn close(&mut self, file: FileToken) {
        self.host.close(file);
        self.events.push(Event::Close { file });
    }
}

impl<H: Transfers> Transfers for Recorder<H> {
    /// # 契約
    /// - 後: 要求を、包んだホストへ渡す前に `Submit` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        self.events.push(Event::Submit { ticket: ticket_key(ticket), transfer: transfer.clone(), now });
        self.host.submit(ticket, transfer, now);
    }

    /// # 契約
    /// - 後: 包んだホストへ取消を求めてから、`Cancel` を記録の終わりに足す @test(a_cancelled_read_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    fn cancel(&mut self, io: IoId, now: Instant) {
        self.host.cancel(io, now);
        self.events.push(Event::Cancel { io: IoKey::of(io), now });
    }

    /// # 契約
    /// - 拒む: 包んだホストに終端した要求が無ければ `None` (それも記録する)
    /// - 後: 包んだホストから取り出し、その答えを `Poll` として記録して返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 無いという答えも記録する
    fn poll(&mut self, now: Instant) -> Option<Finished> {
        let finished = self.host.poll(now);
        let polled = finished.as_ref().map(|finished| Polled {
            ticket: ticket_key(finished.ticket),
            outcome: finished.outcome,
            data: finished.data.clone(),
        });
        self.events.push(Event::Poll { now, finished: polled });
        finished
    }

    /// # 契約
    /// - 後: 包んだホストの答えを `NextReady` として記録して返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn next_ready(&mut self) -> Ready {
        let ready = self.host.next_ready();
        self.events.push(Event::NextReady { ready });
        ready
    }

    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 包んだホストで待ってから、`Await` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn await_ready(&mut self, until: Option<Instant>) {
        self.host.await_ready(until);
        self.events.push(Event::Await { until });
    }
}

impl<H: Clock> Clock for Recorder<H> {
    /// # 契約
    /// - 後: 包んだホストの時刻を返し、`Now` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn now(&mut self) -> Instant {
        let at = self.host.now();
        self.events.push(Event::Now { at });
        at
    }

    /// # 契約
    /// - 後: 包んだホストの壁時計を返し、`Wall` を記録の終わりに足す @test(a_run_that_reads_the_wall_clock_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    fn wall(&mut self) -> WallClock {
        let at = self.host.wall();
        self.events.push(Event::Wall { at });
        at
    }

    /// # 契約
    /// - 後: 包んだホストで眠ってから、`Sleep` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn sleep_until(&mut self, at: Instant) {
        self.host.sleep_until(at);
        self.events.push(Event::Sleep { at });
    }

    /// # 契約
    /// - 後: 包んだホストへした仕事を渡してから、`Ran` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn ran(&mut self, work: Work) {
        self.host.ran(work);
        self.events.push(Event::Ran { work });
    }
}

impl<H: Console> Console for Recorder<H> {
    /// # 契約
    /// - 拒む: 包んだホストの失敗をそのまま返す
    /// - 後: 包んだホストへ書き、その答え (失敗も) を書いたバイトと共に `Write` として記録して返す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 失敗の答えも記録する
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        let result = self.host.write(stream, bytes);
        self.events.push(Event::Write { stream, bytes: bytes.to_vec(), result });
        result
    }
}

impl<H: Screen> Screen for Recorder<H> {
    /// # 契約
    /// - 後: 画面の記録の形 (位置・大きさ・時刻・画素の SHA-256) を記録の終わりに足してから、包んだホストへ渡す @test(a_changed_frame_or_sound_is_found)
    /// - 変える: self.events, self.host
    fn frame(&mut self, frame: Frame) {
        self.events.push(Event::Frame(FrameKey::of(&frame)));
        self.host.frame(frame);
    }

    /// # 契約
    /// - 後: 枠の記録の形を記録の終わりに足してから、包んだホストへ渡す @test(a_changed_frame_or_sound_is_found)
    /// - 変える: self.events, self.host
    fn border(&mut self, border: Border) {
        self.events.push(Event::Border(FrameKey::of_border(&border)));
        self.host.border(border);
    }
}

impl<H: Speaker> Speaker for Recorder<H> {
    /// # 契約
    /// - 後: 音の記録の形 (流れ・時刻・PCM の SHA-256) を記録の終わりに足してから、包んだホストへ渡す @test(a_changed_frame_or_sound_is_found)
    /// - 変える: self.events, self.host
    fn sound(&mut self, sound: Sound) {
        self.events.push(Event::Sound(SoundKey::of(&sound)));
        self.host.sound(sound);
    }
}

impl<H: Browser> Browser for Recorder<H> {
    /// # 契約
    /// - 後: HTML の部品の記録の形 (部品・場所・時刻・文書の SHA-256) を記録の終わりに足してから、包んだホストへ渡す @test(a_changed_page_is_found)
    /// - 変える: self.events, self.host
    fn page(&mut self, page: Page) {
        self.events.push(Event::Page(PageKey::of(&page)));
        self.host.page(page);
    }
}

impl<H: Input> Input for Recorder<H> {
    /// # 契約
    /// - 拒む: 包んだホストに入力が無ければ `None` (それも記録する)
    /// - 後: 包んだホストの答えを `Input` として記録して返す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 無いという答えも記録する
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        let event = self.host.input(now);
        self.events.push(Event::Input { now, event: event.clone() });
        event
    }

    /// # 契約
    /// - 拒む: 次の入力が無ければ `None` (それも記録する)
    /// - 後: 包んだホストの答えを `NextInput` として記録して返す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self.events, self.host
    /// - 失敗: 変えうる self.events, self.host — 無いという答えも記録する
    fn next_input(&mut self) -> Option<Instant> {
        let at = self.host.next_input();
        self.events.push(Event::NextInput { at });
        at
    }
}

impl<H: Control> Control for Recorder<H> {
    /// # 契約
    /// - 後: 包んだホストの実行の番号を返し、`Begin` を記録の終わりに足す @test(any_recorded_run_replays_the_same)
    /// - 変える: self.events, self.host
    fn begin(&mut self) -> InstanceId {
        let instance = self.host.begin();
        self.events.push(Event::Begin { instance: instance.get() });
        instance
    }

    // 実行を止める答えは実行の結果を変える入力なので記録する。止めない答えは、問われるたびに
    // 同じなので記録しない (再生は、記録の次が止める答えでなければ止めない)。
    /// # 契約
    /// - 後: 包んだホストの答えを返し、止めたなら `Halted` を記録の終わりに足す @test(a_halting_host_is_recorded_and_replayed)
    /// - 変える: self.events, self.host
    fn halted(&mut self) -> bool {
        let halted = self.host.halted();
        if halted {
            self.events.push(Event::Halted);
        }
        halted
    }
}
