//! 開いた mmio のファイルの状態 (MMIOINFO の欄) と、入れ物の中の位置。

use sake_save::Save;

/// MMIOINFO の dwFlags: 入れ物を winmm が確保した (MMIO_ALLOCBUF)・書いたままの中身がある (MMIO_DIRTY)。
pub(super) const ALLOCATED: u32 = 0x1_0000;
pub(super) const DIRTY: u32 = 0x1000_0000;

/// MMIOINFO の語の数。
pub(super) const INFO_WORDS: usize = 18;

/// 開いたファイルの状態 (MMIOINFO の欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct File {
    /// dwFlags。
    #[save(1)]
    pub(super) flags: u32,
    /// fccIOProc。
    #[save(2)]
    pub(super) code: u32,
    /// pIOProc。
    #[save(3)]
    pub(super) procedure: u32,
    /// htask。
    #[save(4)]
    pub(super) task: u32,
    /// cchBuffer。
    #[save(5)]
    pub(super) size: u32,
    /// pchBuffer。
    #[save(6)]
    pub(super) buffer: u32,
    /// pchNext。
    #[save(7)]
    pub(super) next: u32,
    /// pchEndRead。
    #[save(8)]
    pub(super) end_read: u32,
    /// pchEndWrite。
    #[save(9)]
    pub(super) end_write: u32,
    /// lBufOffset (入れ物の先頭のファイルの中の位置)。
    #[save(10)]
    pub(super) buffer_at: u32,
    /// lDiskOffset (手続きの今の位置)。
    #[save(11)]
    pub(super) disk_at: u32,
    /// adwInfo。
    #[save(12)]
    pub(super) info: [u32; 3],
}

impl File {
    /// MMIOINFO の語からの状態。
    ///
    /// # 契約
    /// - 後: 欄の順の語の状態 (wErrorRet・予約・hmmio は捨てる) @kani(winmm_mmio_info_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    pub(super) const fn from_words(words: [u32; INFO_WORDS]) -> File {
        let [flags, code, procedure, _, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, first, second, third, _, _, _] = words;
        File { flags, code, procedure, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, info: [first, second, third] }
    }

    /// 番号 `handle` の MMIOINFO の語 (wErrorRet と予約は 0)。
    ///
    /// # 契約
    /// - 後: 欄の順の語 @kani(winmm_mmio_info_words) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    pub(super) const fn words(&self, handle: u32) -> [u32; INFO_WORDS] {
        let [first, second, third] = self.info;
        [
            self.flags, self.code, self.procedure, 0, self.task, self.size, self.buffer, self.next, self.end_read, self.end_write, self.buffer_at, self.disk_at, first, second, third, 0, 0, handle,
        ]
    }

    /// 呼び手が直に読み書きして進めた欄 (dwFlags・pchNext・pchEndRead・pchEndWrite) を取り込む。
    ///
    /// # 契約
    /// - 後: 四つの欄が `given` のもので、他は変わらない @kani(winmm_mmio_given_fields) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &File))]
    pub(super) const fn take(&mut self, given: &File) {
        self.flags = given.flags;
        self.next = given.next;
        self.end_read = given.end_read;
        self.end_write = given.end_write;
    }

    /// 入れ物の中の今の位置のファイルの中の位置。
    ///
    /// # 契約
    /// - 後: 入れ物の先頭の位置に、入れ物の中の位置を足したもの (32 ビットで回る) @kani(winmm_mmio_seek_inside)
    ///
    /// 篩型で絞らない: 欄はどの値でも (回る足し算だけ)
    pub(super) const fn position(&self) -> u32 {
        self.buffer_at.wrapping_add(self.next.wrapping_sub(self.buffer))
    }

    /// 入れ物を空にする: 今の位置を入れ物の先頭にする。
    ///
    /// # 契約
    /// - 後: 今の位置は変わらず、読める中身が無い @kani(winmm_mmio_seek_inside)
    /// - 変える: self
    pub(super) const fn empty(&mut self) {
        self.buffer_at = self.position();
        self.next = self.buffer;
        self.end_read = self.buffer;
    }

    /// 位置 `target` が入れ物の読める中身の中 (終わりを含む) なら、そこへ移る。
    ///
    /// # 契約
    /// - 後: 中なら今の位置が `target` になって真、外なら何も変えずに偽 @kani(winmm_mmio_seek_inside) @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (符号つきで比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub(super) fn move_inside(&mut self, target: u32) -> bool {
        let from = i64::from(self.buffer_at.cast_signed());
        let end = from.saturating_add(i64::from(self.end_read.wrapping_sub(self.buffer).cast_signed()));
        let wanted = i64::from(target.cast_signed());
        if wanted < from || wanted > end {
            return false;
        }
        self.next = self.buffer.wrapping_add(target.wrapping_sub(self.buffer_at));
        true
    }

    /// 入れ物を `buffer` の `size` バイトにする。
    ///
    /// # 契約
    /// - 後: 今の位置と読める中身の終わりが入れ物の先頭で、書ける終わりが入れ物の終わり @kani(winmm_mmio_seek_inside) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (回る足し算だけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    pub(super) const fn place(&mut self, buffer: u32, size: u32) {
        self.buffer = buffer;
        self.size = size;
        self.next = buffer;
        self.end_read = buffer;
        self.end_write = buffer.wrapping_add(size);
    }
}

/// 番地 `from` から `to` までの数 (`to` が前なら 0)。
///
/// # 契約
/// - 後: `to` が後ろなら差、他は 0 @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 番地はどの値でも (前なら 0)
pub(super) const fn span(from: u32, to: u32) -> u32 {
    to.saturating_sub(from)
}
