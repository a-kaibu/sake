//! 位置を渡す読み書きの、始まりと範囲の計算。

use sake_winapi::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use crate::memory::regions::At;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 位置の代わりに渡す、ファイルの今の位置を使う印 (FILE_USE_FILE_POINTER_POSITION)。
const CURRENT_POSITION: u64 = 0xFFFF_FFFF_FFFF_FFFE;

/// 位置の代わりに渡す、ファイルの終わりへ書く印 (FILE_WRITE_TO_END_OF_FILE)。
const END_OF_FILE: u64 = 0xFFFF_FFFF_FFFF_FFFF;

/// 読み書きの向きと、ファイルの開き方。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 読み込み。
    pub reading: bool,
    /// FILE_FLAG_OVERLAPPED で開いたファイル。
    pub asynchronous: bool,
}

/// 開いたファイルの今の位置と長さ。
#[derive(Clone, Copy, Debug)]
pub struct Cursor {
    /// 今の位置。
    pub position: u64,
    /// 長さ。
    pub length: u64,
}

/// 渡された位置 `offset` の読み書きの始まり。
///
/// # 契約
/// - 拒む: 最上位のビットの立つ位置は、書き込みの END_OF_FILE と FILE_FLAG_OVERLAPPED でないファイルの CURRENT_POSITION の他は `None` @kani(overlapped_offsets) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 後: END_OF_FILE は長さ、CURRENT_POSITION は今の位置、他は `offset` のまま @kani(overlapped_offsets)
#[must_use]
pub const fn start_of(offset: u64, asked: Asked, file: Cursor) -> Option<u64> {
    match offset {
        END_OF_FILE if !asked.reading => Some(file.length),
        CURRENT_POSITION if !asked.asynchronous => Some(file.position),
        0..=0x7FFF_FFFF_FFFF_FFFF => Some(offset),
        _ => None,
    }
}

/// `at` から `len` バイトの終わりが、ファイルの位置に収まるか。
///
/// # 契約
/// - 後: 終わりが符号つきの 64 ビットに収まるか @kani(overlapped_ranges_fit)
#[must_use]
pub fn fits(at: u64, len: u32) -> bool {
    match at.checked_add(u64::from(len)) {
        Some(end) => end <= i64::MAX.cast_unsigned(),
        None => false,
    }
}

/// 転送の結果として OVERLAPPED か IO_STATUS_BLOCK に書くもの。
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    /// NTSTATUS。
    pub status: u32,
    /// 運んだバイト数。
    pub count: u32,
}

/// OVERLAPPED の Internal と InternalHigh に書く、結果の状態と転送量。どちらも番地の幅。
///
/// # 契約
/// - 後: 32 ビットは 4 バイトずつ、64 ビットは 8 バイトずつのリトルエンディアン @test(the_status_and_count_fill_two_words)
#[must_use]
pub fn words(word: Word, Outcome { status, count }: Outcome) -> Told {
    let width = low_len(word);
    let mut told = Told { bytes: [0; 16], len: width.saturating_mul(2) };
    for (slot, value) in told.bytes.chunks_mut(width).zip([status, count]) {
        slot.iter_mut().zip(u64::from(value).to_le_bytes()).for_each(|(to, from)| *to = from);
    }
    told
}

/// 転送の結果としてゲストへ書くバイト (16 バイトまで)。WriteFile と ReadFile の一回ごとに作るので、確保しない。
#[derive(Clone, Copy, Debug)]
pub struct Told {
    bytes: [u8; 16],
    len: usize,
}

impl Told {
    /// 転送量だけを書く 4 バイト。
    ///
    /// # 契約
    /// - 後: `done` のリトルエンディアンの 4 バイト @test(the_status_and_count_fill_two_words)
    #[must_use]
    pub fn count(done: u32) -> Told {
        let mut bytes = [0; 16];
        bytes.iter_mut().zip(done.to_le_bytes()).for_each(|(to, from)| *to = from);
        Told { bytes, len: 4 }
    }
}

impl core::ops::Deref for Told {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes.get(..self.len).absent(Absent::PastEnd, &self.bytes)
    }
}

/// 番地の幅 `word` の語のバイトの数。
///
/// # 契約
/// - 後: 4 か 8 @test(the_status_and_count_fill_two_words)
#[must_use]
pub const fn low_len(word: Word) -> usize {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
}

/// 済んでいない読み書きの OVERLAPPED の Internal (STATUS_PENDING)。
pub const STATUS_PENDING: u32 = 0x103;

/// STATUS_PENDING の Internal のバイト列。
///
/// # 契約
/// - 後: 語の幅の STATUS_PENDING @test(the_status_and_count_fill_two_words)
#[must_use]
pub fn pending(word: Word) -> Vec<u8> {
    u64::from(STATUS_PENDING).to_le_bytes().into_iter().take(low_len(word)).collect()
}

/// OVERLAPPED の中の位置 (Offset) の欄の番地。Internal と InternalHigh の二語の後ろで、その 8 バイト後が hEvent。
///
/// # 契約
/// - 後: `base` の二語の後ろ @test(the_status_and_count_fill_two_words)
#[must_use]
pub const fn offset_of(word: Word, base: Va) -> Va {
    Va::new(At { base: At { base: base.get(), offset: word.size() }.address(), offset: word.size() }.address())
}
