//! mmio の一つ一つの関数の進み方。
//!
//! 進み方 ([`Machine`]) はゲストのメモリにも手続きにも触れず、要ることを [`Want`] として頼む。頼んだことの答えを順に覚えて
//! ([`Answer`])、同じ関数を初めから進め直すと、答えのある所は通り過ぎて次に要ることを頼む。こうして、途中で呼び手の手続きや
//! ファイルの読み書きを待つ関数を、上から下への普通の手順として書ける。決まりは全て Windows 実機 (guest/mmiostep.golden・
//! guest/mmiofail.golden・guest/mmiowrite.golden・guest/mmiofile.golden・guest/mmioname.golden) で測った。
//! 開く・閉じるは [`super::opening`]、読み書きは [`super::stream`]、塊は [`super::riff`]。

use sake_num::low_word;
use super::MmioCase;

use super::{DIRTY, File};
use super::opening::KEEP_HANDLE;
use super::want::{Answer, CANNOT_CLOSE, CANNOT_WRITE, CLOSE, DONE, Device, Disk, EMPTY_BUFFER, FAILED, FROM_START, First, OPEN, Call, READ, SEEK, Source, Stepped, Stop, WRITE, WRITE_FLUSH, Want};

/// 一つの関数の進み方: 今の状態と、覚えた答え。
#[derive(Debug)]
pub struct Machine<'a> {
    /// 今の状態。
    pub file: File,
    /// 中身を持つもの。
    pub device: Device,
    /// 覚えた答え。
    past: &'a [Answer],
    /// 次に使う答えの番号。
    at: usize,
}

impl<'a> Machine<'a> {
    /// 状態 `file` から、覚えた答え `past` で進める。
    ///
    /// # 契約
    /// - 後: 答えを一つも使っていない @kani(winmm_mmio_replay)
    #[must_use]
    pub const fn new(file: File, device: Device, past: &'a [Answer]) -> Machine<'a> {
        Machine { file, device, past, at: 0 }
    }
}

impl Machine<'_> {
    /// 関数 `operation` を進める。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること、やり直し、扱わない使い方なら [`Stop`]
    /// - 後: 関数の値 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 答えのある所まで進んで止まる (呼び手は初めの状態からやり直す)
    #[flux_rs::spec(fn(&mut Self, Call) -> Result<u32, Stop>)]
    pub fn run(&mut self, operation: Call) -> Stepped<u32> {
        match operation {
            Call::Open { named } => self.open(named),
            Call::Close { flags } => self.close(flags),
            Call::Read { to, count } => self.read(to, count),
            Call::Write { from, count } => self.write(Source::Guest(from), count),
            Call::Seek { offset, origin } => self.seek(offset, origin),
            Call::Flush { flags } => self.flush(flags),
            Call::SetBuffer { buffer, size } => self.set_buffer(buffer, size),
            Call::Advance { given, flags } => self.advance(given, flags),
            Call::Descend { at, parent, find } => self.descend(at, parent, find),
            Call::Ascend { at, chunk } => self.ascend(at, chunk),
            Call::CreateChunk { at, flags } => self.create_chunk(at, flags),
            Call::Send { message, first, second } => self.tell(message, First::Passed { first, second }, 0),
        }
    }

    /// 頼む。答えを覚えていればそれを使う。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ頼むことの [`Stop::Want`]
    /// - 後: 次の答え。手続きから返った状態があれば今の状態にする @kani(winmm_mmio_replay)
    #[flux_rs::spec(fn(&mut Self, Want) -> Result<Answer, Stop>)]
    pub(crate) fn ask(&mut self, want: Want) -> Stepped<Answer> {
        let answer = *self.past.get(self.at).ok_or(Stop::Want(want))?;
        self.at = self.at.saturating_add(1);
        if let Some(file) = answer.file {
            self.file = file;
        }
        Ok(answer)
    }

    /// 中身を持つものへ知らせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。メモリのファイルへの知らせは `MemoryFileMessage`
    /// - 後: 手続きの値。kernel32 のファイルは [`Machine::disk`] の値 @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(crate) fn tell(&mut self, message: u32, first: First, second: u32) -> Stepped<u32> {
        match self.device {
            Device::Memory => Err(Stop::Refuse(MmioCase::MemoryFileMessage)),
            // kernel32 のファイルの手続きは LPARAM の下の 32 ビット (LONG と DWORD) を使う。
            Device::Disk => match first {
                First::Passed { first, second } => self.disk(message, First::Value(low_word(first)), low_word(second)),
                First::Value(_) | First::Zero | First::Name => self.disk(message, first, second),
            },
            Device::Guest(procedure) => Ok(self.ask(Want::Message { procedure, message, first, second })?.value()),
        }
    }

    /// kernel32 のファイルの手続き ('DOS ')。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。測っていない知らせは `OtherDiskMessage`
    /// - 後: 読み書きは数 (失敗は -1)、位置は新しい位置 (失敗は -1)、開く・閉じるは 0 か mmio のエラー。読み書きと位置は手続きの位置を動かす @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(crate) fn disk(&mut self, message: u32, first: First, second: u32) -> Stepped<u32> {
        let [handle, ..] = self.file.info;
        match (message, first) {
            (READ, First::Value(to)) => {
                let answer = self.ask(Want::Disk(Disk::Read { handle, to, count: second }))?;
                Ok(self.moved(answer))
            }
            (WRITE | WRITE_FLUSH, First::Value(from)) => {
                let answer = self.ask(Want::Disk(Disk::Write { handle, from: Source::Guest(from), count: second }))?;
                Ok(self.moved(answer))
            }
            (WRITE | WRITE_FLUSH, First::Zero) => {
                let answer = self.ask(Want::Disk(Disk::Write { handle, from: Source::Zero, count: second }))?;
                Ok(self.moved(answer))
            }
            (SEEK, First::Value(offset)) => {
                let at = self.ask(Want::Disk(Disk::Seek { handle, offset, origin: second }))?.value();
                if at != FAILED {
                    self.file.disk_at = at;
                }
                Ok(at)
            }
            (OPEN, First::Name | First::Value(_)) => self.disk_open(first == First::Name),
            (CLOSE, First::Value(flags)) => {
                if flags & KEEP_HANDLE != 0 || self.ask(Want::Disk(Disk::Close { handle }))?.value() != 0 {
                    Ok(DONE)
                } else {
                    Ok(CANNOT_CLOSE)
                }
            }
            (_, First::Value(_) | First::Passed { .. } | First::Zero | First::Name) => Err(Stop::Refuse(MmioCase::OtherDiskMessage)),
        }
    }

    /// 読み書きの答え `answer` の数だけ手続きの位置を進める。
    ///
    /// # 契約
    /// - 後: 失敗なら -1 で動かず、他は数だけ進んで数 @kani(winmm_mmio_disk_moves) @test(sake::guests mmiofile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Answer) -> u32)]
    pub(crate) const fn moved(&mut self, answer: Answer) -> u32 {
        let [succeeded, count, ..] = answer.words;
        if succeeded == 0 {
            return FAILED;
        }
        self.file.transferred(count);
        count
    }

    /// 手続きの位置を入れ物の先頭の位置に合わせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 既に合っていれば何も知らせずに真。知らせの答えが -1 なら偽 @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Stop>)]
    pub(crate) fn align(&mut self) -> Stepped<bool> {
        if self.file.disk_at == self.file.buffer_at {
            return Ok(true);
        }
        Ok(self.tell(SEEK, First::Value(self.file.buffer_at), FROM_START)? != FAILED)
    }

    /// 手続きから入れ物を通さずに読むか書く。後の入れ物の位置は手続きの位置。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 手続きの答え。位置を合わせられなければ -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(crate) fn direct(&mut self, message: u32, first: First, count: u32) -> Stepped<u32> {
        let got = if self.align()? { self.tell(message, first, count)? } else { FAILED };
        self.file.buffer_at = self.file.disk_at;
        Ok(got)
    }

    /// 入れ物を手続きの中身で満たす (前の中身は無い)。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 読んだ数で、読める終わりがその分。失敗は -1 で変えない @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    pub(crate) fn fill(&mut self) -> Stepped<u32> {
        if !self.align()? {
            return Ok(FAILED);
        }
        let got = self.tell(READ, First::Value(self.file.buffer), self.file.size)?;
        if got != FAILED {
            self.file.filled(got);
        }
        Ok(got)
    }

    /// 書いたままの中身があれば手続きへ書き出す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: メモリのファイル、入れ物の無いファイル、書いたままの中身の無いファイルは 0。位置を合わせられないか書いた数が違えば 0x106 で旗を残し、他は旗を下ろして 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    pub(crate) fn write_back(&mut self) -> Stepped<u32> {
        if self.device == Device::Memory || self.file.buffer == 0 || self.file.flags & DIRTY == 0 {
            return Ok(DONE);
        }
        self.file.end_read = self.file.end_read.max(self.file.next);
        if !self.align()? {
            return Ok(CANNOT_WRITE);
        }
        let count = self.file.pending();
        if self.tell(WRITE_FLUSH, First::Value(self.file.buffer), count)? != count {
            return Ok(CANNOT_WRITE);
        }
        self.file.written_back();
        Ok(DONE)
    }

    /// mmioFlush。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: [`Machine::write_back`] の答え。成功で MMIO_EMPTYBUF なら入れ物を空にする。メモリのファイルは何もせずに 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Stop>)]
    pub(crate) fn flush(&mut self, flags: u32) -> Stepped<u32> {
        let answer = self.write_back()?;
        if answer == DONE && flags & EMPTY_BUFFER != 0 && self.device != Device::Memory {
            self.file.empty();
        }
        Ok(answer)
    }
}
