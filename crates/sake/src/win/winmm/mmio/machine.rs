//! mmio の一つ一つの関数の進み方。
//!
//! 進み方 ([`Machine`]) はゲストのメモリにも手続きにも触れず、要ることを [`Want`] として頼む。頼んだことの答えを順に覚えて
//! ([`Answer`])、同じ関数を初めから進め直すと、答えのある所は通り過ぎて次に要ることを頼む。こうして、途中で呼び手の手続きや
//! ファイルの読み書きを待つ関数を、上から下への普通の手順として書ける。決まりは全て Windows 実機 (guest/mmiostep.golden・
//! guest/mmiofail.golden・guest/mmiowrite.golden・guest/mmiofile.golden・guest/mmioname.golden) で測った。
//! 開く・閉じるは [`super::opening`]、読み書きは [`super::stream`]、塊は [`super::riff`]。

use crate::win::cases::WinmmCase;

use super::file::{DIRTY, File};
use super::opening::KEEP_HANDLE;
use super::want::{Answer, CANNOT_CLOSE, CANNOT_WRITE, CLOSE, DONE, Device, Disk, EMPTY_BUFFER, FAILED, FROM_START, First, OPEN, Operation, READ, SEEK, Source, Step, Stop, WRITE, WRITE_FLUSH, Want};

/// 一つの関数の進み方: 今の状態と、覚えた答え。
#[derive(Debug)]
pub(super) struct Machine<'a> {
    /// 今の状態。
    pub(super) file: File,
    /// 中身を持つもの。
    pub(super) device: Device,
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
    ///
    /// 篩型で絞らない: 欄はどの値でも (置くだけ)
    #[flux_rs::spec(fn(File, Device, &[Answer]) -> Machine)]
    pub(super) const fn new(file: File, device: Device, past: &'a [Answer]) -> Machine<'a> {
        Machine { file, device, past, at: 0 }
    }
}

impl Machine<'_> {
    /// 関数 `operation` を進める。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること、やり直し、扱わない使い方なら [`Stop`]
    /// - 後: 関数の値 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 答えのある所まで進んで止まる (呼び手は初めの状態からやり直す)
    ///
    /// 篩型で絞らない: 値はどの値でも (関数ごとの決まりは Kani が確かめる)
    #[flux_rs::spec(fn(&mut Self, Operation) -> Result<u32, Stop>)]
    pub(super) fn run(&mut self, operation: Operation) -> Step<u32> {
        match operation {
            Operation::Open { named } => self.open(named),
            Operation::Close { flags } => self.close(flags),
            Operation::Read { to, count } => self.read(to, count),
            Operation::Write { from, count } => self.write(Source::Guest(from), count),
            Operation::Seek { offset, origin } => self.seek(offset, origin),
            Operation::Flush { flags } => self.flush(flags),
            Operation::SetBuffer { buffer, size } => self.set_buffer(buffer, size),
            Operation::Advance { given, flags } => self.advance(given, flags),
            Operation::Descend { at, parent, find } => self.descend(at, parent, find),
            Operation::Ascend { at, chunk } => self.ascend(at, chunk),
            Operation::CreateChunk { at, flags } => self.create_chunk(at, flags),
            Operation::Send { message, first, second } => self.tell(message, First::Value(first), second),
        }
    }

    /// 頼む。答えを覚えていればそれを使う。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ頼むことの [`Stop::Want`]
    /// - 後: 次の答え。手続きから返った状態があれば今の状態にする @kani(winmm_mmio_replay)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, Want) -> Result<Answer, Stop>)]
    pub(super) fn ask(&mut self, want: Want) -> Step<Answer> {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(super) fn tell(&mut self, message: u32, first: First, second: u32) -> Step<u32> {
        match self.device {
            Device::Memory => Err(Stop::Refuse(WinmmCase::MemoryFileMessage)),
            Device::Disk => self.disk(message, first, second),
            Device::Guest(procedure) => Ok(self.ask(Want::Message { procedure, message, first, second })?.value()),
        }
    }

    /// kernel32 のファイルの手続き ('DOS ')。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。測っていない知らせは `OtherDiskMessage`
    /// - 後: 読み書きは数 (失敗は -1)、位置は新しい位置 (失敗は -1)、開く・閉じるは 0 か mmio のエラー。読み書きと位置は手続きの位置を動かす @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (kernel32 が決める)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(super) fn disk(&mut self, message: u32, first: First, second: u32) -> Step<u32> {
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
            (_, First::Value(_) | First::Zero | First::Name) => Err(Stop::Refuse(WinmmCase::OtherDiskMessage)),
        }
    }

    /// 読み書きの答え `answer` の数だけ手続きの位置を進める。
    ///
    /// # 契約
    /// - 後: 失敗なら -1 で動かず、他は数だけ進んで数 @kani(winmm_mmio_disk_moves) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
    #[flux_rs::spec(fn(&mut Self, Answer) -> u32)]
    pub(super) const fn moved(&mut self, answer: Answer) -> u32 {
        let [succeeded, count, ..] = answer.words;
        if succeeded == 0 {
            return FAILED;
        }
        self.file.disk_at = self.file.disk_at.wrapping_add(count);
        count
    }

    /// 手続きの位置を入れ物の先頭の位置に合わせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 既に合っていれば何も知らせずに真。知らせの答えが -1 なら偽 @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Stop>)]
    pub(super) fn align(&mut self) -> Step<bool> {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    pub(super) fn direct(&mut self, message: u32, first: First, count: u32) -> Step<u32> {
        let got = if self.align()? { self.tell(message, first, count)? } else { FAILED };
        self.file.buffer_at = self.file.disk_at;
        Ok(got)
    }

    /// 入れ物を手続きの中身で満たす (前の中身は無い)。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 読んだ数で、読める終わりがその分。失敗は -1 で変えない @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    pub(super) fn fill(&mut self) -> Step<u32> {
        if !self.align()? {
            return Ok(FAILED);
        }
        let got = self.tell(READ, First::Value(self.file.buffer), self.file.size)?;
        if got != FAILED {
            self.file.end_read = self.file.buffer.wrapping_add(got);
        }
        Ok(got)
    }

    /// 書いたままの中身があれば手続きへ書き出す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: メモリのファイル、入れ物の無いファイル、書いたままの中身の無いファイルは 0。位置を合わせられないか書いた数が違えば 0x106 で旗を残し、他は旗を下ろして 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    pub(super) fn write_back(&mut self) -> Step<u32> {
        if self.device == Device::Memory || self.file.buffer == 0 || self.file.flags & DIRTY == 0 {
            return Ok(DONE);
        }
        self.file.end_read = self.file.end_read.max(self.file.next);
        if !self.align()? {
            return Ok(CANNOT_WRITE);
        }
        let count = self.file.end_read.wrapping_sub(self.file.buffer);
        if self.tell(WRITE_FLUSH, First::Value(self.file.buffer), count)? != count {
            return Ok(CANNOT_WRITE);
        }
        self.file.flags &= !DIRTY;
        Ok(DONE)
    }

    /// mmioFlush。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: [`Machine::write_back`] の答え。成功で MMIO_EMPTYBUF なら入れ物を空にする。メモリのファイルは何もせずに 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Stop>)]
    pub(super) fn flush(&mut self, flags: u32) -> Step<u32> {
        let answer = self.write_back()?;
        if answer == DONE && flags & EMPTY_BUFFER != 0 && self.device != Device::Memory {
            self.file.empty();
        }
        Ok(answer)
    }
}
