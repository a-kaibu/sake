//! 塊へ降りる・塊から上がる・塊を作る関数の進み方。

use crate::win::cases::WinmmCase;

use super::chunk::{Chunk, Find, LIST, RIFF, beyond_parent, chunk_end};
use super::file::DIRTY;
use super::machine::Machine;
use super::want::{ASCEND_OUT_OF_RANGE, CANNOT_SEEK, CANNOT_WRITE, CHUNK_NOT_FOUND, DONE, FAILED, FROM_START, INVALID_FLAG, Source, Step, Stop, Want};

/// 塊の頭 (名前と大きさ) と、RIFF・LIST の種類の長さ。
const HEADER_LEN: u32 = 8;
const FORM_LEN: u32 = 4;
/// MMCKINFO の cksize・fccType・dwDataOffset・dwFlags の位置。
const SIZE_AT: u32 = 4;
const FORM_AT: u32 = 8;
const OFFSET_AT: u32 = 12;
pub(super) const FLAGS_AT: u32 = 16;

/// mmioCreateChunk の MMIO_CREATERIFF・MMIO_CREATELIST。
const CREATE_RIFF: u32 = 0x20;
const CREATE_LIST: u32 = 0x40;

impl Machine<'_> {
    /// mmioDescend: 塊の頭を一つ読み、探すものなら降りる。違えば飛ばしてやり直す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること、塊を飛ばした後の [`Stop::Again`]。飛ばす塊の終わりが 31 ビットを越えれば `SkippedChunkOutOfRange`
    /// - 後: 降りれば 0 で、塊の名前・大きさ・種類・中身の位置を書く。頭を読み切れないか親の終わりより後ろなら 0x109、飛ばせなければ 0x107 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Option<Chunk>, Find) -> Result<u32, Stop>)]
    pub(super) fn descend(&mut self, at: u32, parent: Option<Chunk>, find: Find) -> Step<u32> {
        if self.read(at, HEADER_LEN)? != HEADER_LEN {
            return Ok(CHUNK_NOT_FOUND);
        }
        let offset = self.file.position();
        self.ask(Want::Store { at: at.wrapping_add(OFFSET_AT), value: offset })?;
        if parent.is_some_and(|parent| beyond_parent(offset, parent)) {
            return Ok(CHUNK_NOT_FOUND);
        }
        let [id, ..] = self.ask(Want::Load { at })?.words;
        if id == RIFF || id == LIST {
            if self.read(at.wrapping_add(FORM_AT), FORM_LEN)? != FORM_LEN {
                return Ok(CHUNK_NOT_FOUND);
            }
        } else {
            self.ask(Want::Store { at: at.wrapping_add(FORM_AT), value: 0 })?;
        }
        let chunk = Chunk::from_words(self.ask(Want::Load { at })?.words);
        if find.accepts(chunk.id, chunk.form) {
            return Ok(DONE);
        }
        let end = chunk_end(offset, chunk.size).ok_or(Stop::Refuse(WinmmCase::SkippedChunkOutOfRange))?;
        if self.seek(end, FROM_START)? == FAILED {
            return Ok(CANNOT_SEEK);
        }
        Err(Stop::Again)
    }

    /// mmioAscend。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: mmioCreateChunk で作った塊は、今の位置までを大きさとして (奇数なら 0 を一つ足し)、前の大きさと違えば塊の頭へ書いて戻る。今の位置が中身より前か、書けなければ 0x106。他の塊は塊の後へ動き、動けなければ 0x107、終わりが 31 ビットを越えれば 0x110 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 値はどの値でも (手続きの答えが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Chunk) -> Result<u32, Stop>)]
    pub(super) fn ascend(&mut self, at: u32, chunk: Chunk) -> Step<u32> {
        if chunk.flags & DIRTY == 0 {
            let Some(end) = chunk_end(chunk.offset, chunk.size) else { return Ok(ASCEND_OUT_OF_RANGE) };
            return Ok(if self.seek(end, FROM_START)? == FAILED { CANNOT_SEEK } else { DONE });
        }
        let Some(size) = written_size(self.file.position(), chunk.offset) else { return Ok(CANNOT_WRITE) };
        if size & 1 != 0 && self.write(Source::Zero, 1)? != 1 {
            return Ok(CANNOT_WRITE);
        }
        if size == chunk.size {
            return Ok(DONE);
        }
        let end = self.file.position();
        self.ask(Want::Store { at: at.wrapping_add(SIZE_AT), value: size })?;
        let size_place = chunk.offset.wrapping_sub(FORM_LEN);
        if self.seek(size_place, FROM_START)? == FAILED || self.write(Source::Guest(at.wrapping_add(SIZE_AT)), FORM_LEN)? != FORM_LEN {
            return Ok(CANNOT_WRITE);
        }
        self.seek(end, FROM_START)?;
        Ok(DONE)
    }

    /// mmioCreateChunk。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 知らない旗は何もせずに 10。RIFF か LIST の旗なら塊の名前を書き換え、中身の位置を書いてから、頭 (RIFF と LIST は種類も) を一度に書く。書き切れなければ 0x106、他は塊に MMIO_DIRTY を立てて 0 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と旗はどの値でも (知らない旗は 10)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    pub(super) fn create_chunk(&mut self, at: u32, flags: u32) -> Step<u32> {
        if flags & !(CREATE_RIFF | CREATE_LIST) != 0 {
            return Ok(INVALID_FLAG);
        }
        let id = if flags & CREATE_RIFF != 0 {
            Some(RIFF)
        } else if flags & CREATE_LIST != 0 {
            Some(LIST)
        } else {
            None
        };
        if let Some(id) = id {
            self.ask(Want::Store { at, value: id })?;
        }
        let offset = self.file.position().wrapping_add(HEADER_LEN);
        self.ask(Want::Store { at: at.wrapping_add(OFFSET_AT), value: offset })?;
        let len = if id.is_some() { HEADER_LEN.saturating_add(FORM_LEN) } else { HEADER_LEN };
        if self.write(Source::Guest(at), len)? != len {
            return Ok(CANNOT_WRITE);
        }
        self.ask(Want::Store { at: at.wrapping_add(FLAGS_AT), value: DIRTY })?;
        Ok(DONE)
    }
}

/// 今の位置 `position` までの、中身が `offset` から始まる塊の大きさ。
///
/// # 契約
/// - 拒む: 位置が中身より前なら `None` (guest/mmiowrite.golden の tight.before.ascend)
/// - 後: 中身の始まりからの数 @kani(winmm_mmio_spans) @test(sake::guests mmiowrite::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (符号つきで比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn written_size(position: u32, offset: u32) -> Option<u32> {
    if position.cast_signed() < offset.cast_signed() { None } else { Some(position.wrapping_sub(offset)) }
}
