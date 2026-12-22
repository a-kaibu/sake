//! ファイルを開く・閉じる関数と、入れ物を替える関数の進み方。

use crate::win::cases::WinmmCase;
use crate::win::error::WinError;

use super::file::ALLOCATED;
use super::machine::Machine;
use super::want::{CLOSE, DONE, Device, Disk, EMPTY_BUFFER, FAILED, FILE_NOT_FOUND, FROM_HERE, First, OPEN, Opening, Step, Stop, Want};

/// mmioOpen の旗: 完全な名前にする・消す・在るか調べる。
pub(super) const PARSE: u32 = 0x100;
const DELETE: u32 = 0x200;
const EXIST: u32 = 0x4000;
/// ファイルを開かずに終わる旗。
pub(super) const ASKING: u32 = PARSE | DELETE | EXIST;
/// mmioClose の MMIO_FHOPEN。
pub(super) const KEEP_HANDLE: u32 = 0x10;

impl Machine<'_> {
    /// mmioOpen: 入れ物を確保し、手続きへ知らせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。入れ物を確保できなければ `MmioBufferUnavailable`
    /// - 後: 開ければ 0 で、入れ物の先頭の位置が手続きの位置。手続きの 0 でない答えはそのまま返し、確保した入れ物を放す @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<u32, Stop>)]
    pub(super) fn open(&mut self, named: bool) -> Step<u32> {
        const DEFAULT_BUFFER: u32 = 8192;
        let mut size = self.file.size;
        if self.file.flags & ALLOCATED != 0 && size == 0 {
            size = DEFAULT_BUFFER;
        }
        self.renew(self.file.buffer, size)?;
        if self.device == Device::Memory {
            self.file.end_read = self.file.end_write;
            return Ok(DONE);
        }
        let answer = self.tell(OPEN, if named { First::Name } else { First::Value(0) }, 0)?;
        if answer != DONE || self.file.flags & ASKING != 0 {
            self.release()?;
            return Ok(answer);
        }
        self.file.buffer_at = self.file.disk_at;
        Ok(DONE)
    }

    /// kernel32 のファイルを開く。`named` は名前があるか (無ければ adwInfo の一つ目のハンドルを使う)。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 開ければ 0 でハンドルを adwInfo の一つ目に置く。渡されたハンドルは今の位置を尋ねるだけで、答えに関わらず 0。調べる・消す・完全な名前にする旗は開かずに答える。失敗は 0x101 @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<u32, Stop>)]
    pub(super) fn disk_open(&mut self, named: bool) -> Step<u32> {
        let flags = self.file.flags;
        if !named {
            let [handle, ..] = self.file.info;
            self.file.disk_at = self.ask(Want::Disk(Disk::Seek { handle, offset: 0, origin: FROM_HERE }))?.value();
            return Ok(DONE);
        }
        if flags & EXIST != 0 {
            let attributes = self.ask(Want::Disk(Disk::Attributes))?.value();
            return Ok(if attributes == FAILED { FILE_NOT_FOUND } else { DONE });
        }
        if flags & DELETE != 0 {
            let deleted = self.ask(Want::Disk(Disk::Delete))?.value();
            return Ok(if deleted == 0 { FILE_NOT_FOUND } else { DONE });
        }
        if flags & PARSE != 0 {
            let length = self.ask(Want::Disk(Disk::FullName))?.value();
            return Ok(if length == 0 { FILE_NOT_FOUND } else { DONE });
        }
        let opening = Opening::of(flags);
        if !opening.create && self.ask(Want::Search)?.value() == 0 {
            return Ok(FILE_NOT_FOUND);
        }
        let handle = self.ask(Want::Disk(Disk::Open(opening)))?.value();
        if handle == FAILED {
            return Ok(FILE_NOT_FOUND);
        }
        let [first, ..] = &mut self.file.info;
        *first = handle;
        Ok(DONE)
    }

    /// mmioClose。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 書き出せなければ 0x106、手続きの 0 でない答えはそのまま返す (どちらもファイルは開いたまま)。他は確保した入れ物を放して 0 @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Stop>)]
    pub(super) fn close(&mut self, flags: u32) -> Step<u32> {
        let mut answer = self.write_back()?;
        if answer == DONE && self.device != Device::Memory {
            answer = self.tell(CLOSE, First::Value(flags), 0)?;
        }
        if answer == DONE {
            self.release()?;
        }
        Ok(answer)
    }

    /// 入れ物を `buffer` の `size` バイトにする。`buffer` が NULL で大きさがあれば確保する。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。大きさが負か確保できなければ `MmioBufferUnavailable`
    /// - 後: 確保したときだけ MMIO_ALLOCBUF の旗が立つ @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (確保できなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<(), Stop>)]
    pub(super) fn renew(&mut self, buffer: u32, size: u32) -> Step<()> {
        self.file.flags &= !ALLOCATED;
        let mut place = buffer;
        if buffer == 0 && size != 0 {
            if size.cast_signed() > 0 {
                place = self.ask(Want::Allocate { size })?.value();
            }
            if place == 0 {
                return Err(Stop::Refuse(WinmmCase::MmioBufferUnavailable));
            }
            self.file.flags |= ALLOCATED;
        }
        self.file.place(place, size);
        Ok(())
    }

    /// 確保した入れ物を放す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 確保した入れ物なら放して最後のエラーを 0 にし、旗を下ろす。呼び手の入れ物には触れない @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn release(&mut self) -> Step<()> {
        if self.file.flags & ALLOCATED != 0 {
            self.ask(Want::Free { at: self.file.buffer })?;
            self.ask(Want::Error(WinError::SUCCESS))?;
            self.file.flags &= !ALLOCATED;
        }
        Ok(())
    }

    /// mmioSetBuffer。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::renew`] の拒むもの
    /// - 後: 書き出して空にし (失敗は 0x106 で入れ物は前のまま)、確保した前の入れ物を放して、新しい入れ物にする。メモリのファイルは書き出さず、入れ物の先頭の位置を変えない @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (確保できなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    pub(super) fn set_buffer(&mut self, buffer: u32, size: u32) -> Step<u32> {
        let answer = self.flush(EMPTY_BUFFER)?;
        if answer != DONE {
            return Ok(answer);
        }
        self.release()?;
        self.renew(buffer, size)?;
        Ok(DONE)
    }
}
