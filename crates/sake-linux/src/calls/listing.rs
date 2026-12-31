//! ディレクトリの列挙: getdents64・getdents・readdir。

use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use kome::AddrWidth;
use sake_files::store::Store;
use sake_files::{Kind, Listed};
use sake_linux_core::dirent::{self, Entry, Record};
pub(super) use sake_linux_core::dirent::Layout;
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::files::failure;
use crate::calls::{Address, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// getdents の並び (欄が `long`)。
///
/// # 契約
/// - 後: 32 ビットのプロセスは狭い形、64 ビットのプロセスは 64 ビットの形 @test(listing_matches_linux)
pub(super) const fn old(abi: Abi) -> Layout {
    match abi.width() {
        AddrWidth::Bits32 => Layout::Narrow,
        AddrWidth::Bits64 => Layout::Long,
    }
}

/// ファイルの層の名前を、並びにする形にする。番号は置き場所の番号に 1 を足したもの (0 は使わない)。
///
/// # 契約
/// - 後: 番号と種類は `stat` の示すものと同じ @test(listing_matches_linux)
fn entry(listed: &Listed) -> Entry<'_> {
    let kind = match listed.kind {
        Kind::Directory => dirent::Kind::Directory,
        Kind::File => dirent::Kind::File,
        Kind::Link => dirent::Kind::Link,
        Kind::Device(_) => dirent::Kind::Device,
        Kind::Fifo => dirent::Kind::Fifo,
        Kind::Socket => dirent::Kind::Socket,
    };
    Entry { number: listed.number.saturating_add(1), kind, place: listed.place, name: &listed.name }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// getdents64(2)・getdents(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ディレクトリでなければ ENOTDIR、消されていれば ENOENT、初めの名前が `count` に収まらなければ EINVAL、書けなければ EFAULT
    /// - 後: 書いた並びの長さの和。残りが無ければ 0 @test(listing_matches_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 読んだ時刻と、書けない名前の前の部分
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32, Layout) -> Result<u64, Failure>)]
    pub(super) fn list(&mut self, fd: i32, at: Address, count: u32, layout: Layout) -> Result<u64, Failure> {
        let (count, mut done) = (u64::from(count), 0u64);
        let mut stopped = None;
        while let Some(listed) = self.disk.files.listed(fd).map_err(failure)? {
            // (次の位置は、並びを書けたときだけ残る)
            let next = self.disk.files.after(fd).map_err(failure)?;
            let written = Record::new(&entry(&listed), next, done == 0, layout).map_err(Failure::from).and_then(|record| {
                let len = len64(record.len());
                if len > count.saturating_sub(done) {
                    return Err(Errno::Invalid.into());
                }
                self.lay(at.wrapping_add(done), &record).map(|()| len)
            });
            match written {
                Ok(len) => done = done.saturating_add(len),
                Err(Failure::Errno(errno)) => {
                    stopped = Some(errno);
                    break;
                }
                Err(other) => return Err(other),
            }
            self.disk.files.pass(fd).map_err(failure)?;
        }
        self.disk.files.notice(fd).map_err(failure)?;
        self.disk.files.read_through(fd).map_err(failure)?;
        match stopped {
            Some(errno) if done == 0 => Err(errno.into()),
            Some(_) | None => Ok(done),
        }
    }

    /// readdir(2)。名前を一つだけ答える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ディレクトリでなければ ENOTDIR、消されていれば ENOENT、書けなければ EFAULT
    /// - 後: 名前があれば 1、残りが無ければ 0 @test(listing_matches_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 読んだ時刻と、書けない名前の前の部分
    #[flux_rs::spec(fn(&mut Self, i32, Address) -> Result<u64, Failure>)]
    pub(super) fn list_one(&mut self, fd: i32, at: Address) -> Result<u64, Failure> {
        let listed = self.disk.files.listed(fd).map_err(failure)?;
        self.disk.files.notice(fd).map_err(failure)?;
        self.disk.files.read_through(fd).map_err(failure)?;
        let Some(listed) = listed else { return Ok(0) };
        self.lay(at, &Record::single(&entry(&listed))?)?;
        self.disk.files.pass(fd).map_err(failure)?;
        Ok(1)
    }

    /// ゲストの `at` に並びを書く。
    ///
    /// # 契約
    /// - 拒む: 欄の一つでも書けなければ EFAULT
    /// - 後: 全ての欄が書かれ、欄の間は変わらない @test(listing_matches_linux)
    /// - 失敗: 変えうる self.memory — 書けない欄より前の欄だけ
    #[flux_rs::spec(fn(&mut Self, Address, &Record) -> Result<(), Failure>)]
    fn lay(&mut self, at: Address, record: &Record) -> Result<(), Failure> {
        let mut old = vec![0; record.len()];
        let mut room = self.memory.copy_in(at, &mut old)?;
        loop {
            let (bytes, whole) = record.onto(&old, room);
            let wrote = self.memory.copy_out(at, &bytes)?;
            if wrote == bytes.len() {
                return if whole { Ok(()) } else { Err(Errno::BadAddress.into()) };
            }
            // (読めても書けない所があったので、書ける長さで作り直す)
            room = wrote;
        }
    }
}
