//! ホストの境界を数える: 実行統括と互換層がホストを呼んだ回数と、境界を越えて運んだバイト数。
//!
//! [`Tally`] は中のホストへそのまま渡し、数を足すだけなので、実行の結果を変えない
//! (`a_tallied_host_runs_the_same_as_the_bare_host` が確かめる)。

use kome::{Instant, InstanceId, IoId};
use sake::host::input::{Input, InputEvent};
use sake::host::{FileIdentity, Browser, Page, Change, Clock, Console, Control, FileToken, Finished, Frame, Border, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Sound, Speaker, Screen, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer, WallClock, Work};
use sake_num::Clamped;

/// ホストの境界の数。欄を足したら [`Crossings::rows`] にも並べる (分けて読むので、並べ忘れるとビルドが通らない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crossings {
    /// `Namespace::open`
    pub open: u64,
    /// `Namespace::change`
    pub change: u64,
    /// `Namespace::relocate`
    pub relocate: u64,
    /// `Namespace::link`
    pub link: u64,
    /// `Namespace::identify`
    pub identify: u64,
    /// `Namespace::list`
    pub list: u64,
    /// `Namespace::close`
    pub close: u64,
    /// `Transfers::submit`
    pub submit: u64,
    /// `Transfers::cancel`
    pub cancel: u64,
    /// `Transfers::poll` (終端が無くても数える)
    pub poll: u64,
    /// `Transfers::next_ready`
    pub next_ready: u64,
    /// `Transfers::await_ready`
    pub await_ready: u64,
    /// `Clock::now`
    pub now: u64,
    /// `Clock::wall`
    pub wall: u64,
    /// `Clock::sleep_until`
    pub sleep: u64,
    /// `Clock::ran`
    pub ran: u64,
    /// `Console::write`
    pub console: u64,
    /// `Control::begin`
    pub begin: u64,
    /// `Control::halted`
    pub halted: u64,
    /// `Speaker::sound`
    pub sound: u64,
    /// `Screen::frame`
    pub frame: u64,
    /// `Browser::page`
    pub page: u64,
    /// `Input::input`
    pub input: u64,
    /// `Input::next_input`
    pub next_input: u64,
    /// 書き込みの要求が運んだバイト (`Transfer::Write` の内容)。
    pub write_bytes: u64,
    /// 読み出しの要求の長さの和 (`Transfer::Read` の len)。
    pub read_bytes: u64,
    /// 終端が返した内容のバイト (`Finished::data`)。
    pub finished_bytes: u64,
    /// コンソールへ書いたバイト。
    pub console_bytes: u64,
    /// 画面の画素のバイト。
    pub frame_bytes: u64,
    /// 鳴らした PCM のバイト。
    pub sound_bytes: u64,
    /// HTML の部品へ渡した文書のバイト。
    pub page_bytes: u64,
}

impl Crossings {
    /// 名前と値の組 (名前は表の欄の名前。`host.` で始まる)。
    ///
    /// # 契約
    /// - 後: 全ての欄を一つずつ、違う名前で並べた組 @test(every_crossing_has_its_own_row)
    #[must_use]
    pub const fn rows(self) -> [(&'static str, u64); 31] {
        let Crossings { open, change, relocate, link, identify, list, close, submit, cancel, poll, next_ready, await_ready, now, wall, sleep, ran, console, begin, halted, sound, frame, page, input, next_input, write_bytes, read_bytes, finished_bytes, console_bytes, frame_bytes, sound_bytes, page_bytes } = self;
        [
            ("host.open", open),
            ("host.change", change),
            ("host.relocate", relocate),
            ("host.link", link),
            ("host.identify", identify),
            ("host.list", list),
            ("host.close", close),
            ("host.submit", submit),
            ("host.cancel", cancel),
            ("host.poll", poll),
            ("host.next_ready", next_ready),
            ("host.await_ready", await_ready),
            ("host.now", now),
            ("host.wall", wall),
            ("host.sleep", sleep),
            ("host.ran", ran),
            ("host.console", console),
            ("host.begin", begin),
            ("host.halted", halted),
            ("host.sound", sound),
            ("host.frame", frame),
            ("host.page", page),
            ("host.input", input),
            ("host.next_input", next_input),
            ("host.write_bytes", write_bytes),
            ("host.read_bytes", read_bytes),
            ("host.finished_bytes", finished_bytes),
            ("host.console_bytes", console_bytes),
            ("host.frame_bytes", frame_bytes),
            ("host.sound_bytes", sound_bytes),
            ("host.page_bytes", page_bytes),
        ]
    }
}

/// 一つ足す (u64 の上限で止まる)。
///
/// # 契約
/// - 後: `count` を一つ増やす (上限で止まる) @test(a_tallied_host_runs_the_same_as_the_bare_host)
/// - 変える: count
const fn bump(count: &mut u64) {
    *count = count.saturating_add(1);
}

/// `bytes` バイトを足す (u64 の上限で止まる)。
///
/// # 契約
/// - 後: `count` を `bytes` だけ増やす (上限で止まる) @test(a_tallied_host_runs_the_same_as_the_bare_host)
/// - 変える: count
fn add(count: &mut u64, bytes: usize) {
    *count = count.saturating_add(u64::clamped(bytes));
}

/// 境界を数えるホスト。
#[derive(Debug)]
pub struct Tally<H> {
    /// 中のホスト。
    pub inner: H,
    /// 数。
    pub crossings: Crossings,
}

impl<H> Tally<H> {
    /// `inner` を包む。
    ///
    /// # 契約
    /// - 後: 何も数えていない、`inner` へ渡すホスト @test(a_tallied_host_runs_the_same_as_the_bare_host)
    pub fn new(inner: H) -> Tally<H> {
        Tally { inner, crossings: Crossings::default() }
    }
}

impl<H: Namespace> Namespace for Tally<H> {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        bump(&mut self.crossings.open);
        self.inner.open(path, how)
    }

    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        bump(&mut self.crossings.change);
        self.inner.change(path, change)
    }

    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        bump(&mut self.crossings.relocate);
        self.inner.relocate(from, to, how)
    }

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        bump(&mut self.crossings.link);
        self.inner.link(existing, name)
    }

    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        bump(&mut self.crossings.identify);
        self.inner.identify(path)
    }

    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        bump(&mut self.crossings.list);
        self.inner.list(path)
    }

    fn close(&mut self, file: FileToken) {
        bump(&mut self.crossings.close);
        self.inner.close(file);
    }
}

impl<H: Transfers> Transfers for Tally<H> {
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        bump(&mut self.crossings.submit);
        match &transfer {
            Transfer::Read { len, .. } => add(&mut self.crossings.read_bytes, usize::clamped(*len)),
            Transfer::Write { data, .. } => add(&mut self.crossings.write_bytes, data.bytes().len()),
            Transfer::Resize { .. } => {}
        }
        self.inner.submit(ticket, transfer, now);
    }

    fn cancel(&mut self, io: IoId, now: Instant) {
        bump(&mut self.crossings.cancel);
        self.inner.cancel(io, now);
    }

    fn poll(&mut self, now: Instant) -> Option<Finished> {
        bump(&mut self.crossings.poll);
        let finished = self.inner.poll(now);
        if let Some(finished) = &finished {
            add(&mut self.crossings.finished_bytes, finished.data.len());
        }
        finished
    }

    fn next_ready(&mut self) -> Ready {
        bump(&mut self.crossings.next_ready);
        self.inner.next_ready()
    }

    fn await_ready(&mut self, until: Option<Instant>) {
        bump(&mut self.crossings.await_ready);
        self.inner.await_ready(until);
    }
}

impl<H: Clock> Clock for Tally<H> {
    fn now(&mut self) -> Instant {
        bump(&mut self.crossings.now);
        self.inner.now()
    }

    fn wall(&mut self) -> WallClock {
        bump(&mut self.crossings.wall);
        self.inner.wall()
    }

    fn sleep_until(&mut self, at: Instant) {
        bump(&mut self.crossings.sleep);
        self.inner.sleep_until(at);
    }

    fn ran(&mut self, work: Work) {
        bump(&mut self.crossings.ran);
        self.inner.ran(work);
    }
}

impl<H: Console> Console for Tally<H> {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        bump(&mut self.crossings.console);
        add(&mut self.crossings.console_bytes, bytes.len());
        self.inner.write(stream, bytes)
    }
}

impl<H: Control> Control for Tally<H> {
    fn begin(&mut self) -> InstanceId {
        bump(&mut self.crossings.begin);
        self.inner.begin()
    }

    fn halted(&mut self) -> bool {
        bump(&mut self.crossings.halted);
        self.inner.halted()
    }
}

impl<H: Speaker> Speaker for Tally<H> {
    fn sound(&mut self, sound: Sound) {
        bump(&mut self.crossings.sound);
        match &sound {
            Sound::Play { bytes, .. } => add(&mut self.crossings.sound_bytes, bytes.len()),
            Sound::Music { file, .. } => add(&mut self.crossings.sound_bytes, file.len()),
            Sound::Open { .. } | Sound::Speed { .. } | Sound::Close { .. } | Sound::Volume { .. } => {}
        }
        self.inner.sound(sound);
    }
}

impl<H: Screen> Screen for Tally<H> {
    fn frame(&mut self, frame: Frame) {
        bump(&mut self.crossings.frame);
        add(&mut self.crossings.frame_bytes, frame.shown.bytes());
        self.inner.frame(frame);
    }

    fn border(&mut self, border: Border) {
        bump(&mut self.crossings.frame);
        add(&mut self.crossings.frame_bytes, border.shown.bytes());
        self.inner.border(border);
    }
}

impl<H: Browser> Browser for Tally<H> {
    fn page(&mut self, page: Page) {
        bump(&mut self.crossings.page);
        match &page {
            Page::Load { html, .. } => add(&mut self.crossings.page_bytes, html.len()),
            Page::Open { .. } | Page::Place { .. } | Page::Close { .. } => {}
        }
        self.inner.page(page);
    }
}

impl<H: Input> Input for Tally<H> {
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        bump(&mut self.crossings.input);
        self.inner.input(now)
    }

    fn next_input(&mut self) -> Option<Instant> {
        bump(&mut self.crossings.next_input);
        self.inner.next_input()
    }
}
