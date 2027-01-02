//! `opendir` の一族と `getcwd`。並びは `getdirentries64` と同じものを読む。

use std::collections::VecDeque;

use sake_core::host::{Clock, Console};
use sake_files::Path;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::working::{self, Asked, Room};
use sake_mem::guest::len64;
use sake_process::input::Input;

use super::super::names::record;
use super::super::{Service, Stop};
use crate::end::Case;
use crate::flags;

/// `struct dirent` の大きさ。
const DIRENT: u64 = 1048;
/// 一度に読む長さ。
const BATCH: usize = 8192;
/// `O_RDONLY | O_DIRECTORY | O_CLOEXEC`。
const DIRECTORY: u32 = 0x0110_0000;

/// 開いた `DIR`。番地は、`readdir` が返す入れ物でもある。
#[derive(Clone, Debug)]
pub(super) struct Listing {
    block: u64,
    fd: i32,
    /// 読んでまだ渡していない名前。
    ready: VecDeque<Vec<u8>>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `opendir(name)`。開けなければ errno を残して NULL。
    pub(super) fn open_directory(&mut self, name: u64) -> Result<u64, Stop> {
        let path = self.text(name)?;
        let how = flags::opening(DIRECTORY, 0).map_err(|_| Stop::Unmeasured(Case::Flags))?;
        let fd = match self.files.open(Path::here(&path), how).map_err(Stop::from) {
            Ok(fd) => fd,
            Err(Stop::Errno(error)) => return self.set_errno(error).map(|()| 0),
            Err(other) => return Err(other),
        };
        let block = self.allocate(DIRENT)?;
        if block == 0 {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        self.libc.listings.push(Listing { block, fd, ready: VecDeque::new() });
        Ok(block)
    }

    /// `opendir` が返した `block` の位置。他の番地への呼び出しは確かめていない。
    fn listing(&self, block: u64) -> Result<usize, Stop> {
        self.libc.listings.iter().position(|listing| listing.block == block).ok_or(Stop::Unmeasured(Case::Address))
    }

    /// 次の名前の `struct dirent`。無ければ None。
    fn next_name(&mut self, block: u64) -> Result<Option<Vec<u8>>, Stop> {
        let at = self.listing(block)?;
        let Some(listing) = self.libc.listings.get_mut(at) else { return Err(Stop::Unmeasured(Case::Address)) };
        if let Some(next) = listing.ready.pop_front() {
            return Ok(Some(next));
        }
        let fd = listing.fd;
        let listed = self.files.read_directory(fd, BATCH)?;
        let mut ready = listed.entries.iter().map(record).collect::<Result<VecDeque<_>, _>>()?;
        let next = ready.pop_front();
        if let Some(listing) = self.libc.listings.get_mut(at) {
            listing.ready = ready;
        }
        Ok(next)
    }

    /// `readdir(directory)`。終わりは NULL で、errno は変えない。
    pub(super) fn next_entry(&mut self, block: u64) -> Result<u64, Stop> {
        match self.next_name(block)? {
            Some(entry) => self.store(block, &entry).map(|()| block),
            None => Ok(0),
        }
    }

    /// `readdir_r(directory, entry, &result)`。
    pub(super) fn next_entry_into(&mut self, block: u64, entry: u64, result: u64) -> Result<u64, Stop> {
        let given = match self.next_name(block)? {
            Some(name) => {
                self.store(entry, &name)?;
                entry
            }
            None => 0,
        };
        self.store(result, &given.to_le_bytes())?;
        Ok(0)
    }

    /// `dirfd(directory)`。
    pub(super) fn directory_descriptor(&self, block: u64) -> Result<u64, Stop> {
        let at = self.listing(block)?;
        let listing = self.libc.listings.get(at).ok_or(Stop::Unmeasured(Case::Address))?;
        Ok(u64::from(listing.fd.cast_unsigned()))
    }

    /// `closedir(directory)`。
    pub(super) fn close_directory(&mut self, block: u64) -> Result<u64, Stop> {
        let at = self.listing(block)?;
        let listing = self.libc.listings.remove(at);
        self.files.close(listing.fd)?;
        self.libc.heap.release(listing.block);
        Ok(0)
    }

    /// `getcwd(buffer, size)`。
    pub(super) fn working_directory(&mut self, buffer: u64, size: u64) -> Result<u64, Stop> {
        let mut name = self.files.current()?;
        name.push(0);
        let at = match working::room(Asked { buffer, size }, len64(name.len())) {
            Some(Ok(Room::Given(at))) => at,
            Some(Ok(Room::Made(length))) => self.allocate(length)?,
            Some(Err(error)) => return self.set_errno(error).map(|()| 0),
            None => return Err(Stop::Unmeasured(Case::Address)),
        };
        if at == 0 {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        self.store(at, &name)?;
        Ok(at)
    }
}
