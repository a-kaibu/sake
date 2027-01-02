//! inotify の呼び出し (`inotify_init`・`inotify_init1`・`inotify_add_watch`・`inotify_rm_watch` と読み出し)。

use sake_files::Links;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Change, Entry, FileId, Filled, Files, Notice, Path, Status, Sought};
use sake_guestmem::region::Region;
use sake_linux_core::inotify::{self, Flags, Happening, Instance, Mask, Under};
use sake_num::{Absent, len64, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::calls::files::failure;
use crate::calls::{Piece, Service};
use crate::calls::values::transfer;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// inotify の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyCall {
    /// inotify_init (旗の無いもの)。
    Init,
    /// inotify_init1。
    InitFlags,
    /// inotify_add_watch。
    Add,
    /// inotify_rm_watch。
    Remove,
}

/// 開いている inotify の記述子の、知らせの列の全て。全てのプロセスで分け合う。
#[derive(Debug, Default)]
pub(crate) struct Notifiers(BTreeMap<u64, Instance<FileId>>);

/// ファイルの層の知らせの旗。
const fn bits(change: Change) -> u32 {
    match change {
        Change::Accessed => inotify::ACCESS,
        Change::Modified => inotify::MODIFY,
        Change::Attributes => inotify::ATTRIB,
        Change::Opened => inotify::OPEN,
        Change::Closed { wrote: true } => inotify::CLOSE_WRITE,
        Change::Closed { wrote: false } => inotify::CLOSE_NOWRITE,
        Change::Moved => inotify::MOVE_SELF,
        Change::Destroyed => inotify::DELETE_SELF,
    }
}

/// 知らせ一つを、列に渡す。
fn tell(instance: &mut Instance<FileId>, notice: &Notice) {
    match notice {
        Notice::Object { file, change: Change::Destroyed, .. } => instance.destroyed(*file),
        Notice::Object { file, directory, under, change } => {
            let under = under.as_ref().map(|under| Under { directory: under.directory, name: &under.name, unlinked: under.unlinked });
            instance.happened(Happening { file: Some(*file), under, directory: *directory, bits: bits(*change), cookie: 0 });
        }
        Notice::Entry { directory, name, of_directory, entry } => {
            let (bits, cookie) = match *entry {
                Entry::Created => (inotify::CREATE, 0),
                Entry::Removed => (inotify::DELETE, 0),
                Entry::MovedFrom { cookie } => (inotify::MOVED_FROM, cookie),
                Entry::MovedTo { cookie } => (inotify::MOVED_TO, cookie),
            };
            instance.happened(Happening { file: None, under: Some(Under { directory: *directory, name, unlinked: false }), directory: *of_directory, bits, cookie });
        }
    }
}

impl Notifiers {
    /// ファイルに起きたことを列に積み、閉じた記述子の列を捨てて、読めるようになったことをファイルの層に伝える。
    ///
    /// # 契約
    /// - 後: 残した知らせは無い。見張りが一つも無ければ、ファイルの層は知らせを残さない @test(processes_behave_like_linux)
    pub(crate) fn settle<S: Store>(&mut self, files: &mut Files<S>) {
        if self.0.is_empty() {
            return;
        }
        let open = files.notifiers();
        let mut kept = BTreeMap::new();
        for id in open {
            if let Some(instance) = self.0.remove(&id) {
                kept.insert(id, instance);
            }
        }
        self.0 = kept;
        let notices = files.take_notices();
        let mut watching = false;
        let mut ids = Vec::new();
        for id in self.0.keys() {
            ids.push(*id);
        }
        for id in ids {
            let Some(instance) = self.0.get_mut(&id) else { continue };
            let before = instance.queued_bytes();
            for notice in &notices {
                tell(instance, notice);
            }
            watching |= instance.watching();
            files.notifier_filled(id, Filled { readable: instance.waiting(), arrived: instance.queued_bytes() > before });
        }
        files.keep_notices(watching);
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// inotify の呼び出し `call` を行う。
    ///
    /// # 契約
    /// - 拒む: 旗、記述子、名前と権限を Linux の順に確かめて断る
    /// - 後: 記述子か、見張りの番号か、0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 読んだ時刻と、伸ばしたスタックだけ
    pub(in crate::calls) fn inotify(&mut self, call: NotifyCall, [first, second, third, ..]: [u64; 6]) -> Result<u64, Failure> {
        match call {
            NotifyCall::Init => self.notifier_start(0),
            NotifyCall::InitFlags => self.notifier_start(low32(first)),
            NotifyCall::Add => self.watch_add(low32(first).cast_signed(), second, low32(third)),
            NotifyCall::Remove => self.watch_remove(low32(first).cast_signed(), low32(second).cast_signed()),
        }
    }

    fn notifier_start(&mut self, flags: u32) -> Result<u64, Failure> {
        let setup = Flags(flags).setup()?;
        self.notify.settle(&mut self.disk.files);
        if self.notify.0.len() >= inotify::MOST_INSTANCES {
            return Err(Errno::TooManyOpen.into());
        }
        let status = if setup.nonblock { Status::NONE.with(Status::NONBLOCK) } else { Status::NONE };
        let (fd, id) = self.disk.files.notifier_open(status, setup.close_on_exec).map_err(failure)?;
        self.notify.0.insert(id, Instance::default());
        Ok(u64::from(fd.cast_unsigned()))
    }

    /// 記述子 `fd` の見張りの番号。開いていなければ EBADF、inotify でなければ EINVAL。
    fn notifier(&self, fd: i32) -> Result<u64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        self.disk.files.notifier_of(fd).map_err(failure)
    }

    fn watch_add(&mut self, fd: i32, path: u64, mask: u32) -> Result<u64, Failure> {
        let mask = Mask::checked(mask)?;
        let id = self.notifier(fd)?;
        let name = self.name_at(path)?;
        let file = self.disk.files.watchable_file(Path::here(&name), Sought { follow: if mask.follows() { Links::Follow } else { Links::Keep }, only_directory: mask.only_directory() }).map_err(failure)?;
        // (ここまでの出来事は、新しい見張りに届けない)
        self.notify.settle(&mut self.disk.files);
        let instance = self.notify.0.get_mut(&id).ok_or_else(|| crate::end::state("inotify の列が無い"))?;
        let number = instance.watch(file, mask)?;
        self.disk.files.keep_notices(true);
        Ok(u64::from(number.cast_unsigned()))
    }

    fn watch_remove(&mut self, fd: i32, number: i32) -> Result<u64, Failure> {
        let id = self.notifier(fd)?;
        self.notify.settle(&mut self.disk.files);
        let instance = self.notify.0.get_mut(&id).ok_or_else(|| crate::end::state("inotify の列が無い"))?;
        instance.unwatch(number)?;
        self.disk.files.notifier_filled(id, Filled { readable: true, arrived: true });
        Ok(0)
    }

    /// inotify の記述子の列のバイト数 (`FIONREAD`)。inotify でなければ `None`。
    pub(in crate::calls) fn queued_notices(&self, fd: i32) -> Option<u64> {
        let id = self.disk.files.notifier_of(fd).ok()?;
        Some(self.notify.0.get(&id).map(Instance::queued_bytes).absent(Absent::NotFound, 0))
    }

    /// inotify の記述子から読む。並びは一つずつを別の読み出しとして扱う (Linux)。
    ///
    /// # 契約
    /// - 拒む: 何も無く待たない印があれば EAGAIN、始めの知らせが入らなければ EINVAL、書けなければ EFAULT
    /// - 後: 読んだ知らせのバイト数 (待つ前の分を足す) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory, self.notify — 書けない知らせは失う
    pub(in crate::calls) fn read_notifier(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        let id = self.notifier(fd)?;
        let before = self.done();
        let mut done = 0_u64;
        for &(start, len) in pieces {
            let end = done.saturating_add(len);
            if before > 0 && end <= before {
                done = end;
                continue;
            }
            let instance = self.notify.0.get_mut(&id).ok_or_else(|| crate::end::state("inotify の列が無い"))?;
            let records = match instance.read(transfer(len)) {
                Ok(records) => records,
                Err(sake_linux_core::errno::Errno::Again) => match self.blocked(fd, done)? {
                    Failure::Waits(waits) => return Err(Failure::Waits(waits)),
                    again if done == 0 => return Err(again),
                    Failure::Errno(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_) => return Ok(done),
                },
                Err(_) if done > 0 => return Ok(done),
                Err(errno) => return Err(errno.into()),
            };
            let readable = instance.waiting();
            self.disk.files.notifier_filled(id, Filled { readable, arrived: false });
            if self.memory.copy_out(start, &records)? < records.len() {
                return Err(Errno::BadAddress.into());
            }
            done = done.saturating_add(len64(records.len()));
            if len64(records.len()) != len {
                break;
            }
        }
        Ok(done)
    }
}
