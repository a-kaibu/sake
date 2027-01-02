//! ホストの境界を数える: 実行統括と互換層がホストを呼んだ回数と、境界を越えて運んだバイト数。
//!
//! [`Tally`] は中のホストへそのまま渡し、数を足すだけなので、実行の結果を変えない
//! (`a_tallied_host_runs_the_same_as_the_bare_host` が確かめる)。

use kome::{Instant, InstanceId, IoId};
use sake::host::input::{Input, InputEvent};
use sake::host::{FileIdentity, Browser, Page, Change, Clock, Console, Control, FileToken, Finished, Frame, Border, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Sound, Speaker, Screen, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer, WallClock, Work};
use sake_num::Clamped;
mod crossings;
pub use crossings::Crossings;
use crossings::{bump, add};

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
            Sound::Open { .. } | Sound::Speed { .. } | Sound::Close { .. } | Sound::Volume { .. } | Sound::Loudness { .. } => {}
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
