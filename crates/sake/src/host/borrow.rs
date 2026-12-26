//! 借りたホスト (`&mut H`) もホストである。[`crate::run::run`] は呼び出し側のホストを借りて、
//! [`crate::session::Session`] はホストを持って、同じ実行統括を使う。

use kome::{Instant, IoId};

use super::{Browser, Page, Change, FileIdentity, FileToken, Finished, Frame, Border, HostPath, Input, InputEvent, Listed, OpenHow, Opened, Ready, Relocation, Screen, Sound, Speaker, Namespace, Transfers, StorageError, Ticket, Transfer};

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

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        (**self).link(existing, name)
    }

    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        (**self).identify(path)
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

impl<T: Speaker + ?Sized> Speaker for &mut T {
    fn sound(&mut self, sound: Sound) {
        (**self).sound(sound);
    }
}

impl<T: Screen + ?Sized> Screen for &mut T {
    fn frame(&mut self, frame: Frame) {
        (**self).frame(frame);
    }

    fn border(&mut self, border: Border) {
        (**self).border(border);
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
