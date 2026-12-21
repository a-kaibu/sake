//! 借りたホスト (`&mut H`) もホストである。[`crate::run::run`] は呼び出し側のホストを借りて、
//! [`crate::session::Session`] はホストを持って、同じ実行統括を使う。

use kome::{Instant, InstanceId, IoId};

use super::{Browser, Page, Change, Clock, Console, Control, FileToken, Finished, Frame, HostPath, Input, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, Screen, Sound, Speaker, Namespace, Transfers, StorageError, Stream, Ticket, Transfer};

impl<T: Namespace + ?Sized> Namespace for &mut T {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        (**self).open(path, how)
    }

    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        (**self).change(path, change)
    }

    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        (**self).relocate(from, to, how)
    }

    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        (**self).list(path)
    }

    fn close(&mut self, file: FileToken) {
        (**self).close(file);
    }
}

impl<T: Transfers + ?Sized> Transfers for &mut T {
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        (**self).submit(ticket, transfer, now);
    }

    fn cancel(&mut self, io: IoId, now: Instant) {
        (**self).cancel(io, now);
    }

    fn poll(&mut self, now: Instant) -> Option<Finished> {
        (**self).poll(now)
    }

    fn next_ready(&mut self) -> Ready {
        (**self).next_ready()
    }

    fn await_ready(&mut self, until: Option<Instant>) {
        (**self).await_ready(until);
    }
}

impl<T: Clock + ?Sized> Clock for &mut T {
    fn now(&mut self) -> Instant {
        (**self).now()
    }

    fn wall(&mut self) -> super::WallClock {
        (**self).wall()
    }

    fn sleep_until(&mut self, at: Instant) {
        (**self).sleep_until(at);
    }

    ///
    /// 篩型で絞らない: 歩数はどの値でも (記録するだけ)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn ran(&mut self, steps: u64) {
        (**self).ran(steps);
    }
}

impl<T: Console + ?Sized> Console for &mut T {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<(), StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        (**self).write(stream, bytes)
    }
}

impl<T: Control + ?Sized> Control for &mut T {
    fn begin(&mut self) -> InstanceId {
        (**self).begin()
    }

    fn halted(&mut self) -> bool {
        (**self).halted()
    }
}

impl<T: Speaker + ?Sized> Speaker for &mut T {
    fn sound(&mut self, sound: Sound) {
        (**self).sound(sound);
    }
}

impl<T: Screen + ?Sized> Screen for &mut T {
    fn frame(&mut self, frame: Frame) {
        (**self).frame(frame);
    }
}

impl<T: Browser + ?Sized> Browser for &mut T {
    fn page(&mut self, page: Page) {
        (**self).page(page);
    }
}

impl<T: Input + ?Sized> Input for &mut T {
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        (**self).input(now)
    }

    fn next_input(&mut self) -> Option<Instant> {
        (**self).next_input()
    }
}
