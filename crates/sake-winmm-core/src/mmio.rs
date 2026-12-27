//! 開いた mmio のファイルの状態 (MMIOINFO の欄) と、入れ物の中の位置と写す数の計算。

#[cfg(kani)]
pub mod any;
#[cfg(kani)]
mod proofs;
pub mod open;
#[cfg(test)]
mod tests;

use sake_save::Save;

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
    #[save(1)]
    pub flags: u32,
    /// fccIOProc。
    #[save(2)]
    pub code: u32,
    /// pIOProc。
    #[save(3)]
    pub procedure: u32,
    /// htask。
    #[save(4)]
    pub task: u32,
    /// cchBuffer。
    #[save(5)]
    pub size: u32,
    /// pchBuffer。
    #[save(6)]
    pub buffer: u32,
    /// pchNext。
    #[save(7)]
    pub next: u32,
    /// pchEndRead。
    #[save(8)]
    pub end_read: u32,
    /// pchEndWrite。
    #[save(9)]
    pub end_write: u32,
    /// lBufOffset (入れ物の先頭のファイルの中の位置)。
    #[save(10)]
    pub buffer_at: u32,
    /// lDiskOffset (手続きの今の位置)。
    #[save(11)]
    pub disk_at: u32,
    /// adwInfo。
    #[save(12)]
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

    /// 手続きが `count` バイト読み書きした。
    ///
    /// # 契約
    /// - 後: 手続きの位置が数だけ進む @kani(winmm_mmio_disk_moves)
    pub const fn transferred(&mut self, count: u32) {
        self.disk_at = self.disk_at.wrapping_add(count);
    }

    /// 入れ物の先頭から `got` バイトを読んだ。
    ///
    /// # 契約
    /// - 後: 読める終わりが入れ物の先頭から数だけ先 @kani(winmm_mmio_fill_spans)
    pub const fn filled(&mut self, got: u32) {
        self.end_read = self.buffer.wrapping_add(got);
    }

    /// 入れ物の先頭から読める終わりまでの数。
    ///
    /// # 契約
    /// - 後: 読める終わりと入れ物の先頭の差 @kani(winmm_mmio_fill_spans)
    #[must_use]
    pub const fn pending(&self) -> u32 {
        self.end_read.wrapping_sub(self.buffer)
    }

    /// 書き出した後: DIRTY を下ろす。
    ///
    /// # 契約
    /// - 後: 他の旗は変わらない @test(dropping_a_mark_keeps_the_rest)
    pub const fn written_back(&mut self) {
        self.flags &= !DIRTY;
    }

    /// 入れ物を返した後: ALLOCATED を下ろす。
    ///
    /// # 契約
    /// - 後: 他の旗は変わらない @test(dropping_a_mark_keeps_the_rest)
    pub const fn released(&mut self) {
        self.flags &= !ALLOCATED;
    }
}

/// 番地 `from` から `to` までの数 (`to` が前なら 0)。
///
/// # 契約
/// - 後: `to` が後ろなら差、他は 0 @kani(winmm_mmio_distances)
const fn span(from: u32, to: u32) -> u32 {
    to.saturating_sub(from)
}

/// 入れ物の番地と大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// 番地。
    pub buffer: u32,
    /// バイト数。
    pub size: u32,
}

/// 入れ物を伸ばす指定の量と、足りない数。
#[derive(Clone, Copy, Debug)]
pub struct Growth {
    /// 伸ばす指定 (adwInfo の一つ目)。
    pub step: u32,
    /// 足りない数。
    pub short: u32,
}

/// `count` バイトの読み書きで、`done` バイトまで済んだ進み。
#[derive(Clone, Copy, Debug)]
pub struct Transfer {
    /// 頼まれた数。
    pub count: u32,
    /// 済んだ数。
    pub done: u32,
}

impl Transfer {
    /// 残りの数。
    ///
    /// # 契約
    /// - 後: 頼まれた数から済んだ数を引いたもの (0 より小さくならない) @test(a_transfer_counts_down)
    #[must_use]
    pub const fn left(self) -> u32 {
        self.count.saturating_sub(self.done)
    }

    /// 手元の `room` バイトで今回写す数。
    ///
    /// # 契約
    /// - 後: 残りと `room` の小さい方 @test(a_transfer_counts_down)
    #[must_use]
    pub fn part(self, room: u32) -> u32 {
        self.left().min(room)
    }

    /// `part` バイトを写した後。
    ///
    /// # 契約
    /// - 後: 済んだ数が増える @test(a_transfer_counts_down)
    #[must_use]
    pub const fn step(self, part: u32) -> Transfer {
        Transfer { count: self.count, done: self.done.saturating_add(part) }
    }

    /// 残りを `room` バイトで写すのに足りない数。
    ///
    /// # 契約
    /// - 後: 頼まれた数が `room` を越える分 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn short(self, room: u32) -> u32 {
        self.count.saturating_sub(room)
    }

    /// ゲストの番地 `base` の、済んだ所の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn at(self, base: u32) -> u32 {
        base.wrapping_add(self.done)
    }

    /// 済んだ数と、直に `got` バイト写した数の和。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn with(self, got: u32) -> u32 {
        self.done.wrapping_add(got)
    }
}

/// ファイルの終わりの位置。
#[derive(Clone, Copy, Debug)]
pub struct Ending(pub u32);

/// 動く量。
#[derive(Clone, Copy, Debug)]
pub struct Distance(pub u32);

impl Ending {
    /// 終わりから `distance` 戻った位置。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る差 @test(seeking_moves_around_the_word)
    #[must_use]
    pub const fn back(self, distance: Distance) -> u32 {
        self.0.wrapping_sub(distance.0)
    }
}

impl Distance {
    /// 位置 `from` から進んだ位置。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(seeking_moves_around_the_word)
    #[must_use]
    pub const fn past(self, from: &File) -> u32 {
        from.position().wrapping_add(self.0)
    }
}
