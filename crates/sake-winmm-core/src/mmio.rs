//! 開いた mmio のファイルの状態 (MMIOINFO の欄) と、入れ物の中の位置と写す数の計算。

mod info;
mod transfer;
pub use self::transfer::{Held, Growth, Transfer, Ending, Distance};
#[cfg(kani)]
pub mod any;
#[cfg(kani)]
mod proofs;
pub mod open;
mod procedure;
pub mod fourcc;
pub mod machine;
#[cfg(kani)]
mod machine_proofs;
mod opening;
pub mod calls;
pub mod entry;
pub mod rows;
pub mod run;
mod perform;
pub mod procs;
pub mod table;
mod riff;
mod stream;
pub mod want;
pub use opening::{ASKING, PARSE};
pub use riff::FLAGS_AT;
pub use info::{error_ret_at, len as info_len};
#[cfg(test)]
mod tests;

use sake_save::Save;

sake_core::cases! {
    /// mmio の関数の進み方の、扱わない使い方。
    MmioCase {
        ChunkIsItsParent = "親と同じ MMCKINFO へ降りる",
        MmioChangedByProcedure = "手続きの中から同じ HMMIO を使う",
        MmioHandlesExhausted = "HMMIO の値を使い切る",
        MmioNameTooLong = "完全な名前が MAX_PATH を超える mmioOpen",
        NonAsciiFourcc = "ASCII でない塊の名前",
        OtherMmioOpen = "測っていない mmioOpen の指定",
        UnmeasuredAnsiName = "1252 の制御文字かサロゲートのある UTF-16 の名前",
        UnreadableChunkInfo = "読めない MMCKINFO",
        UnreadableMmioData = "読めない書く元",
        UnwritableBuffer = "書けない入れ物",
        UnwritableChunkInfo = "書けない MMCKINFO",
        NameOverMaxPath = "MAX_PATH を超える名前",
        NullName = "NULL の名前",
        UnwritableMmioInfo = "書けない MMIOINFO",
        UnreadableMmioInfo = "読めない MMIOINFO",
        UnopenedMmio = "開いていない HMMIO",
        OtherMmioFlags = "測っていない mmio の旗",
        GrowCallersBuffer = "呼び手の入れ物を伸ばすメモリのファイル (Windows では壊れる)",
        MemoryFileMessage = "メモリのファイルへの知らせ",
        MmioBufferUnavailable = "確保できない mmio の入れ物",
        NegativeBufferedRead = "入れ物のあるファイルの負の数の mmioRead (Windows では戻らない)",
        OtherDiskMessage = "測っていない DOS の手続きへの知らせ",
        SkippedChunkOutOfRange = "終わりが 31 ビットを越える塊を飛ばす",
    }
}

/// MMIOINFO の dwFlags: 入れ物を winmm が確保した (MMIO_ALLOCBUF)・書いたままの中身がある (MMIO_DIRTY)。
pub const ALLOCATED: u32 = 0x1_0000;
/// MMIOINFO の dwFlags の MMIO_DIRTY。
pub const DIRTY: u32 = 0x1000_0000;

/// MMIOINFO の語の数。
pub const INFO_WORDS: usize = 18;

/// 開いたファイルの状態 (MMIOINFO の欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct File {
    /// dwFlags。
    pub flags: u32,
    /// fccIOProc。
    pub code: u32,
    /// pIOProc。
    pub procedure: u32,
    /// htask。
    pub task: u32,
    /// cchBuffer。
    pub size: u32,
    /// pchBuffer。
    pub buffer: u32,
    /// pchNext。
    pub next: u32,
    /// pchEndRead。
    pub end_read: u32,
    /// pchEndWrite。
    pub end_write: u32,
    /// lBufOffset (入れ物の先頭のファイルの中の位置)。
    pub buffer_at: u32,
    /// lDiskOffset (手続きの今の位置)。
    pub disk_at: u32,
    /// adwInfo。
    pub info: [u32; 3],
}

impl File {
    /// MMIOINFO の語からの状態。
    ///
    /// # 契約
    /// - 後: 欄の順の語の状態 (wErrorRet・予約・hmmio は捨てる) @kani(winmm_mmio_info_words)
    #[must_use]
    pub const fn from_words(words: [u32; INFO_WORDS]) -> File {
        let [flags, code, procedure, _, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, first, second, third, _, _, _] = words;
        File { flags, code, procedure, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, info: [first, second, third] }
    }

    /// 番号 `handle` の MMIOINFO の語 (wErrorRet と予約は 0)。
    ///
    /// # 契約
    /// - 後: 欄の順の語 @kani(winmm_mmio_info_words) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    #[must_use]
    pub const fn words(&self, handle: u32) -> [u32; INFO_WORDS] {
        let [first, second, third] = self.info;
        [
            self.flags, self.code, self.procedure, 0, self.task, self.size, self.buffer, self.next, self.end_read, self.end_write, self.buffer_at, self.disk_at, first, second, third, 0, 0, handle,
        ]
    }

    /// 呼び手が直に読み書きして進めた欄 (dwFlags・pchNext・pchEndRead・pchEndWrite) を取り込む。
    ///
    /// # 契約
    /// - 後: 四つの欄が `given` のもので、他は変わらない @kani(winmm_mmio_given_fields) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &File))]
    pub const fn take(&mut self, given: &File) {
        self.flags = given.flags;
        self.next = given.next;
        self.end_read = given.end_read;
        self.end_write = given.end_write;
    }

    /// 入れ物の中の今の位置のファイルの中の位置。
    ///
    /// # 契約
    /// - 後: 入れ物の先頭の位置に、入れ物の中の位置を足したもの (32 ビットで回る) @kani(winmm_mmio_seek_inside)
    #[must_use]
    pub const fn position(&self) -> u32 {
        self.buffer_at.wrapping_add(self.next.wrapping_sub(self.buffer))
    }

    /// 入れ物を空にする: 今の位置を入れ物の先頭にする。
    ///
    /// # 契約
    /// - 後: 今の位置は変わらず、読める中身が無い @kani(winmm_mmio_seek_inside)
    pub const fn empty(&mut self) {
        self.buffer_at = self.position();
        self.next = self.buffer;
        self.end_read = self.buffer;
    }

    /// 位置 `target` が入れ物の読める中身の中 (終わりを含む) なら、そこへ移る。
    ///
    /// # 契約
    /// - 後: 中なら今の位置が `target` になって真、外なら何も変えずに偽 @kani(winmm_mmio_seek_inside) @test(sake::guests mmiostep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub fn move_inside(&mut self, target: u32) -> bool {
        let from = i64::from(self.buffer_at.cast_signed());
        let end = from.saturating_add(i64::from(self.end_read.wrapping_sub(self.buffer).cast_signed()));
        let wanted = i64::from(target.cast_signed());
        if wanted < from || wanted > end {
            return false;
        }
        self.next = self.buffer.wrapping_add(target.wrapping_sub(self.buffer_at));
        true
    }

    /// 入れ物を `held` にする。
    ///
    /// # 契約
    /// - 後: 今の位置と読める中身の終わりが入れ物の先頭で、書ける終わりが入れ物の終わり @kani(winmm_mmio_seek_inside) @test(sake::guests mmiofile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Held))]
    pub const fn place(&mut self, held: Held) {
        self.buffer = held.buffer;
        self.size = held.size;
        self.next = held.buffer;
        self.end_read = held.buffer;
        self.end_write = held.buffer.wrapping_add(held.size);
    }

    /// 伸ばして動かした入れ物 `held` へ移る。今の位置の入れ物の中の位置は変わらず、読める中身の終わりは前の書ける終わりになる。
    ///
    /// # 契約
    /// - 後: 入れ物の中の位置が同じ @test(a_relocated_buffer_keeps_its_offset)
    pub const fn relocate(&mut self, held: Held) {
        let (old, next) = (self.buffer, self.next);
        self.place(held);
        self.next = held.buffer.wrapping_add(next.wrapping_sub(old));
        self.end_read = self.end_write;
    }

    /// 伸ばした後の大きさ。伸ばせなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの正の数で表せなければ `None`
    /// - 後: 大きさに `grown` の大きい方を足したもの @test(a_growth_adds_the_larger_step)
    #[must_use]
    pub fn grown_size(&self, grown: Growth) -> Option<u32> {
        self.size.checked_add(grown.step.max(grown.short)).filter(|size| size.cast_signed() > 0)
    }

    /// 今の位置から読める数。
    ///
    /// # 契約
    /// - 後: 読める中身の終わりまでの数 @test(a_cursor_moves_by_what_it_read)
    #[must_use]
    pub const fn readable(&self) -> u32 {
        span(self.next, self.end_read)
    }

    /// 今の位置から書ける数。
    ///
    /// # 契約
    /// - 後: 書ける終わりまでの数 @test(a_cursor_moves_by_what_it_wrote)
    #[must_use]
    pub const fn writable(&self) -> u32 {
        span(self.next, self.end_write)
    }

    /// `part` バイトを読んだ後。
    ///
    /// # 契約
    /// - 後: 今の位置が進む @test(a_cursor_moves_by_what_it_read)
    pub const fn read_past(&mut self, part: u32) {
        self.next = self.next.wrapping_add(part);
    }

    /// `part` バイトを書いた後。
    ///
    /// # 契約
    /// - 後: 今の位置が進み、DIRTY が立ち、読める終わりは今の位置より手前にならない @test(a_cursor_moves_by_what_it_wrote)
    pub const fn wrote(&mut self, part: u32) {
        self.next = self.next.wrapping_add(part);
        self.flags |= DIRTY;
        if self.next > self.end_read {
            self.end_read = self.next;
        }
    }

    /// 入れ物の中身の終わりのファイルの中の位置 (メモリのファイルの終わり)。
    ///
    /// # 契約
    /// - 後: 入れ物の先頭の位置に、読める中身の数を足したもの (32 ビットで回る) @test(the_end_of_a_buffer_is_past_its_content)
    #[must_use]
    pub const fn content_end(&self) -> u32 {
        self.buffer_at.wrapping_add(self.end_read.wrapping_sub(self.buffer))
    }
}

/// 番地 `from` から `to` までの数 (`to` が前なら 0)。
///
/// # 契約
/// - 後: `to` が後ろなら差、他は 0 @kani(winmm_mmio_distances)
const fn span(from: u32, to: u32) -> u32 {
    to.saturating_sub(from)
}
