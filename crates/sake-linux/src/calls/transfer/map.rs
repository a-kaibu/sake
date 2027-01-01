//! 対応づけるファイルの内容を読む。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Device, Kind, Shown, Stat};
use sake_guestmem::region::Region;
use sake_process::space::page_up;

use crate::calls::Service;
use crate::calls::files::failure;
use crate::disk::Port;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Direction, Failure, FileMap, MACHINE_MEMORY, PROT_WRITE, SharedFile, Source};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 記述子 `descriptor` を対応づけるときの、指すもの。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 標準の入出力は向き、他はファイル @test(memory_calls_match_linux)
    pub(in crate::calls) fn mappable(&self, descriptor: u32, offset: u64) -> Option<Direction> {
        let port = self.disk.port(descriptor).ok()?;
        Some(match port {
            Some(Port::Input) => Direction::Read,
            Some(Port::Output(_)) => Direction::Write,
            None => {
                let fd = descriptor.cast_signed();
                if self.disk.files.counts(fd) {
                    return Some(Direction::Counter);
                }
                match self.disk.files.device(fd).ok()? {
                    Some(device) => {
                        let access = self.disk.files.opened(fd).ok()?.access;
                        Direction::Device { zero: device == Device::Zero, reads: access.reads(), writes: access.writes(), shifted: offset != 0 }
                    }
                    // (名前空間も内容を持たないので、ディレクトリと同じ答え)
                    None if self.disk.files.namespace_of(fd).ok()?.is_some() => Direction::Read,
                    None => match self.disk.files.stat_open(fd) {
                        Ok(Shown::Node(Stat { kind: Kind::File, .. })) => Direction::Regular { reads: self.disk.files.opened(fd).ok()?.access.reads() },
                        // ディレクトリは内容を対応づけられないので、読むだけの端と同じ答え (ENODEV)。
                        Ok(Shown::Node(Stat { kind: Kind::Directory, .. })) => Direction::Read,
                        _ => Direction::File,
                    },
                }
            }
        })
    }

    /// 普通のファイルの `MAP_PRIVATE`。`offset` はファイルの中の位置。
    ///
    /// # 契約
    /// - 拒む: 読めるように開いていなければ EACCES、位置がファイルの位置に収まらなければ EOVERFLOW。他は [`ProcessMemory::map_file`] と同じ
    /// - 後: 対応づけた番地 @test(file_mappings_match_linux)
    pub(in crate::calls) fn map_regular(&mut self, request: FileMap) -> Result<u64, Failure> {
        let fd = request.descriptor.cast_signed();
        if !self.disk.files.opened(fd).map_err(failure)?.access.reads() {
            return Err(Errno::Access.into());
        }
        let mapped = self.disk.files.keep_mapped_open(fd).map_err(failure)?;
        let part = self.part(&request)?;
        self.memory.map_file(request, mapped.map(|file| Source { file }), &part)
    }

    /// 普通のファイルの `MAP_SHARED`。内容は映すプロセスの全てで一つで、書いた所はファイルへ戻る ([`crate::pagecache`])。
    ///
    /// # 契約
    /// - 拒む: 書ける権限を書けないファイルに求めるか、読めるように開いていなければ EACCES。引いた名前の無いものは扱わない
    ///   使い方。他は [`ProcessMemory::map_view`] と同じ
    /// - 後: 対応づけた番地 @test(file_mappings_match_linux)
    pub(in crate::calls) fn map_shared(&mut self, request: FileMap) -> Result<u64, Failure> {
        let FileMap { len, bits, descriptor, offset, .. } = request;
        let fd = descriptor.cast_signed();
        let access = self.disk.files.opened(fd).map_err(failure)?.access;
        if !access.writes() && bits & PROT_WRITE != 0 || !access.reads() {
            return Err(Errno::Access.into());
        }
        let mapped = self.disk.files.keep_mapped_open(fd).map_err(failure)?;
        let (Some(mapped), Some(file)) = (mapped, self.disk.files.file(fd).map_err(failure)?) else { return Err(Failure::Unsupported(Case::FileMapping)) };
        // (機械のメモリより多くは置けない)
        if len > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        let part = offset..offset.saturating_add(page_up(len));
        let (object, length) = self.pages.open(&mut self.disk.files, &mut self.memory.space, (file, part))?;
        self.disk.files.notice(fd).map_err(failure)?;
        self.memory.map_view(request, Some(mapped), SharedFile { object, length, writable: access.writes() })
    }

    /// `request` の指す位置からのファイルの内容 (長さまで)。
    fn part(&mut self, request: &FileMap) -> Result<Vec<u8>, Failure> {
        let FileMap { len, descriptor, offset, .. } = *request;
        let fd = descriptor.cast_signed();
        let Shown::Node(stat) = self.disk.files.stat_open(fd).map_err(failure)? else { return Err(Errno::NoDevice.into()) };
        let offset = i64::try_from(offset).map_err(|_| Errno::Overflow)?;
        let left = stat.size.saturating_sub(offset.cast_unsigned()).min(len);
        // (機械のメモリより多くは置けない)
        if left > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        let mut part = vec![0; usize::try_from(left).map_err(|_| Errno::NoMemory)?];
        let mut done = 0;
        while done < part.len() {
            let Some(rest) = part.get_mut(done..) else { break };
            let from = offset.saturating_add(i64::try_from(done).map_err(|_| Errno::Overflow)?);
            let count = self.disk.files.peek_at(fd, rest, from).map_err(failure)?;
            if count == 0 {
                break;
            }
            done = done.saturating_add(count);
        }
        part.truncate(done);
        // (対応づけは読んだ時刻を残すが、見張りには読んだと知らせない)
        self.disk.files.notice(fd).map_err(failure)?;
        Ok(part)
    }
}
