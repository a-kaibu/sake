//! 読む・書く・動く関数と、入れ物を先へ進める関数の進み方。

use crate::win::cases::WinmmCase;
use crate::win::error::WinError;

use super::file::{ALLOCATED, DIRTY, File, span};
use super::machine::Machine;
use super::want::{CANNOT_EXPAND, CANNOT_READ, DONE, Device, EMPTY_BUFFER, FAILED, FROM_END, FROM_HERE, FROM_START, First, READ, SEEK, Source, Step, Stop, UNBUFFERED, WRITE, Want, advanced, source_from};
/// mmioAdvance の MMIO_WRITE。
const FOR_WRITING: u32 = 1;

impl Machine<'_> {
    /// mmioRead。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。入れ物のある、メモリでないファイルの負の数は `NegativeBufferedRead` (Windows では戻らない)
    /// - 後: 読んだ数。手続きの失敗は、写した後でも -1。メモリのファイルの負の数は 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (負の数は拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    pub(super) fn read(&mut self, to: u32, count: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        if !memory && self.file.buffer == 0 {
            return self.direct(READ, First::Value(to), count);
        }
        if count.cast_signed() < 0 {
            return if memory { Ok(0) } else { Err(Stop::Refuse(WinmmCase::NegativeBufferedRead)) };
        }
        let mut done = 0u32;
        loop {
            let left = count.saturating_sub(done);
            let part = left.min(span(self.file.next, self.file.end_read));
            if part != 0 {
                self.ask(Want::Copy { to: to.wrapping_add(done), from: Source::Guest(self.file.next), count: part })?;
                self.file.next = self.file.next.wrapping_add(part);
                done = done.saturating_add(part);
            }
            let left = count.saturating_sub(done);
            if left == 0 || memory {
                return Ok(done);
            }
            if self.write_back()? != DONE {
                return Ok(FAILED);
            }
            self.file.empty();
            if left > self.file.size {
                let got = self.direct(READ, First::Value(to.wrapping_add(done)), left)?;
                return Ok(if got == FAILED { FAILED } else { done.wrapping_add(got) });
            }
            match self.fill()? {
                FAILED => return Ok(FAILED),
                0 => return Ok(done),
                _ => {}
            }
        }
    }

    /// mmioWrite。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::grow`] の拒むもの
    /// - 後: 書いた数。負の数は -1。メモリのファイルに収まらなければ (伸ばせなければ) 何も書かずに -1。入れ物が一杯になれば手続きへ書き出し、失敗は写した分を残して -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (負の数は -1)
    #[flux_rs::spec(fn(&mut Self, Source, u32) -> Result<u32, Stop>)]
    pub(super) fn write(&mut self, from: Source, count: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        if !memory && self.file.buffer == 0 {
            return self.direct(WRITE, source_from(from, 0), count);
        }
        if count.cast_signed() < 0 {
            return Ok(FAILED);
        }
        if memory {
            let room = span(self.file.next, self.file.end_write);
            if count > room && !self.grow(count.saturating_sub(room))? {
                return Ok(FAILED);
            }
        }
        let mut done = 0u32;
        loop {
            let part = count.saturating_sub(done).min(span(self.file.next, self.file.end_write));
            if part != 0 {
                self.ask(Want::Copy { to: self.file.next, from: advanced(from, done), count: part })?;
                self.file.next = self.file.next.wrapping_add(part);
                self.file.flags |= DIRTY;
                self.file.end_read = self.file.end_read.max(self.file.next);
                done = done.saturating_add(part);
            }
            let left = count.saturating_sub(done);
            if left == 0 {
                return Ok(done);
            }
            if self.write_back()? != DONE {
                return Ok(FAILED);
            }
            self.file.empty();
            if left > self.file.size {
                let got = self.direct(WRITE, source_from(from, done), left)?;
                return Ok(if got == FAILED { FAILED } else { done.wrapping_add(got) });
            }
        }
    }

    /// メモリのファイルを、`short` バイト足りないときに伸ばす。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。呼び手の入れ物を伸ばす指定は `GrowCallersBuffer` (Windows では壊れる)
    /// - 後: 伸ばす指定 (adwInfo の一つ目) が 0 なら偽。確保した入れ物なら指定と `short` の大きい方だけ伸び、最後のエラーが 0 で真。入れ物が NULL なら ERROR_NOT_ENOUGH_MEMORY で偽 @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 数はどの値でも (確保できなければ偽)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<bool, Stop>)]
    pub(super) fn grow(&mut self, short: u32) -> Step<bool> {
        let [by, ..] = self.file.info;
        if by == 0 {
            return Ok(false);
        }
        if self.file.buffer == 0 {
            self.ask(Want::Error(WinError::NOT_ENOUGH_MEMORY))?;
            return Ok(false);
        }
        if self.file.flags & ALLOCATED == 0 {
            return Err(Stop::Refuse(WinmmCase::GrowCallersBuffer));
        }
        let size = self.file.size.checked_add(by.max(short)).filter(|size| size.cast_signed() > 0).ok_or(Stop::Refuse(WinmmCase::MmioBufferUnavailable))?;
        let (old, next) = (self.file.buffer, self.file.next);
        let buffer = self.ask(Want::Resize { at: old, size })?.value();
        if buffer == 0 {
            return Err(Stop::Refuse(WinmmCase::MmioBufferUnavailable));
        }
        self.ask(Want::Error(WinError::SUCCESS))?;
        self.file.place(buffer, size);
        self.file.next = buffer.wrapping_add(next.wrapping_sub(old));
        self.file.end_read = self.file.end_write;
        Ok(true)
    }

    /// mmioSeek。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 新しい位置。元が今なら今の位置から足し、終わりなら終わりから引き、知らない元は 0。読める中身の中なら入れ物の中で動き、外ならメモリのファイルは動かずに -1、他は書き出して入れ物を空にする (手続きは動かさない) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    pub(super) fn seek(&mut self, offset: u32, origin: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        let target = match origin {
            FROM_START => offset,
            FROM_HERE => self.file.position().wrapping_add(offset),
            FROM_END => {
                let end = if memory { self.file.buffer_at.wrapping_add(self.file.end_read.wrapping_sub(self.file.buffer)) } else { self.tell(SEEK, First::Value(0), FROM_END)? };
                if end == FAILED {
                    return Ok(FAILED);
                }
                end.wrapping_sub(offset)
            }
            _ => 0,
        };
        if self.file.move_inside(target) {
            return Ok(target);
        }
        if memory || self.write_back()? != DONE {
            return Ok(FAILED);
        }
        self.file.empty();
        self.file.buffer_at = target;
        Ok(target)
    }

    /// mmioAdvance。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::grow`] の拒むもの
    /// - 後: 入れ物が無ければ 0x10A。呼び手の MMIOINFO の進めた欄を取り込み、書き出して入れ物を今の位置へ進め、MMIO_WRITE でなければ満たす (終わりでも 0)。成功なら今の状態を呼び手の MMIOINFO へ書く。メモリのファイルは読みなら 0x105、書きなら伸ばせれば 0、伸ばせなければ 0x108 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, Option<(u32, File)>, u32) -> Result<u32, Stop>)]
    pub(super) fn advance(&mut self, given: Option<(u32, File)>, flags: u32) -> Step<u32> {
        if self.device != Device::Memory && self.file.buffer == 0 {
            return Ok(UNBUFFERED);
        }
        if let Some((_, given)) = &given {
            self.file.take(given);
        }
        let writing = flags & FOR_WRITING != 0;
        if self.device == Device::Memory {
            if !writing {
                return Ok(CANNOT_READ);
            }
            if !self.grow(0)? {
                return Ok(CANNOT_EXPAND);
            }
        } else {
            let answer = self.flush(EMPTY_BUFFER)?;
            if answer != DONE {
                return Ok(answer);
            }
            if !writing && self.fill()? == FAILED {
                return Ok(CANNOT_READ);
            }
        }
        if let Some((at, _)) = given {
            self.ask(Want::Tell { at })?;
        }
        Ok(DONE)
    }
}
