//! 中身がホストにあるファイルを、読むときに取りに行く置き場所。大きなディレクトリを木に写しても、読まないファイルの中身は
//! 運ばない。書き換えるときに、中身を全部メモリへ移してから書く (ホストの元は変えない)。

use std::ops::Range;

use sake_num::len64;
use sake_ordered::BTreeMap;

use crate::at_most;

use super::{ContentId, InMemory, PAGE, PAGE_LEN, Side, Space, Store, StoreError};

/// 中身を持つホスト。
pub trait Origin {
    /// 番号 `key` の中身を `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `StoreError`
    /// - 後: 読んだ長さ。`out` の先頭がその内容で、短いのは内容の終わりだけ @test(lent_contents_match_contents_in_memory)
    /// - 失敗: 変えうる self, out — 途中まで読むことがある
    fn read(&mut self, key: Key, at: u64, out: &mut [u8]) -> Result<usize, StoreError>;
}

/// ホストの中身の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(pub u64);

/// ホストにある中身: 番号と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Borrowed {
    /// [`Origin::read`] に渡す番号。
    pub key: Key,
    /// 中身のバイト数。
    pub size: u64,
}

/// 中身をメモリに持つホスト: 番号は並びの位置。
impl Origin for Vec<Vec<u8>> {
    fn read(&mut self, key: Key, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let contents = usize::try_from(key.0).ok().and_then(|key| self.get(key)).ok_or(StoreError::Failed)?;
        let from = at_most(at, contents.len());
        let rest = contents.get(from..).ok_or(StoreError::Failed)?;
        let count = rest.len().min(out.len());
        let (to, from) = (out.get_mut(..count).ok_or(StoreError::Failed)?, rest.get(..count).ok_or(StoreError::Failed)?);
        to.copy_from_slice(from);
        Ok(count)
    }
}

/// [`InMemory`] と、中身がホストにある内容。ホストにある内容は置き場所の大きさに数えない。
#[derive(Clone, Debug)]
pub struct Outside<O> {
    memory: InMemory,
    far: BTreeMap<ContentId, Borrowed>,
    origin: O,
}

impl<O: Origin> Outside<O> {
    /// `origin` の中身を借りる、空の置き場所。メモリに置けるのは `limit` バイトまで。
    ///
    /// # 契約
    /// - 後: 内容は無い @test(lent_contents_match_contents_in_memory)
    #[must_use]
    pub const fn new(limit: u64, origin: O) -> Outside<O> {
        Outside { memory: InMemory::new(limit), far: BTreeMap::new(), origin }
    }

    /// 作った空の内容 `file` を、ホストの中身 `far` にする。
    ///
    /// # 契約
    /// - 拒む: `file` が無ければ `StoreError::Failed`
    /// - 後: `file` の内容はホストの中身 @test(lent_contents_match_contents_in_memory)
    pub fn lend(&mut self, file: ContentId, far: Borrowed) -> Result<(), StoreError> {
        self.memory.size(file)?;
        self.far.insert(file, far);
        Ok(())
    }

    /// ホストにある中身の先頭 `keep` バイト (とその長さまで) をメモリへ移し、ホストから借りるのをやめる。
    ///
    /// # 契約
    /// - 拒む: 読めないか置けなければ `StoreError`。拒んだときは借りたままで、内容は変わらない
    /// - 後: `file` がホストにあれば、内容は元の先頭 `min(keep, 長さ)` バイトでメモリにある @test(lent_contents_match_contents_in_memory)
    fn settle(&mut self, file: ContentId, keep: u64) -> Result<(), StoreError> {
        let Some(&Borrowed { key, size }) = self.far.get(&file) else { return Ok(()) };
        let end = keep.min(size);
        let mut piece = vec![0u8; PAGE_LEN];
        let mut at = 0u64;
        while at < end {
            let want = at_most(end.saturating_sub(at), PAGE_LEN);
            let piece = piece.get_mut(..want).ok_or(StoreError::Failed)?;
            let got = self.origin.read(key, at, piece)?;
            if got == 0 {
                // (ホストの中身が、写した時より短くなった)
                return Err(StoreError::Failed);
            }
            self.memory.write(file, at, piece.get(..got).ok_or(StoreError::Failed)?)?;
            at = at.saturating_add(len64(got));
        }
        self.far.remove(&file);
        Ok(())
    }
}

impl<O: Origin> Store for Outside<O> {
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn create(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.memory.create(file)
    }

    fn size(&self, file: ContentId) -> Result<u64, StoreError> {
        match self.far.get(&file) {
            Some(far) => Ok(far.size),
            None => self.memory.size(file),
        }
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let Some(&Borrowed { key, size }) = self.far.get(&file) else { return self.memory.read(file, at, out) };
        let rest = at_most(size.saturating_sub(at), out.len());
        let mut done = 0usize;
        while done < rest {
            let place = out.get_mut(done..rest).ok_or(StoreError::Failed)?;
            let got = self.origin.read(key, at.saturating_add(len64(done)), place)?;
            if got == 0 {
                return Err(StoreError::Failed);
            }
            done = done.saturating_add(got);
        }
        Ok(done)
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError> {
        if !data.is_empty() {
            self.settle(file, u64::MAX)?;
        }
        self.memory.write(file, at, data)
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError> {
        self.settle(file, size)?;
        self.memory.resize(file, size)
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: ContentId, span: Range<u64>, grow: bool) -> Result<(), StoreError> {
        self.settle(file, u64::MAX)?;
        self.memory.reserve(file, span, grow)
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>) -> Result<(), StoreError>)]
    fn punch(&mut self, file: ContentId, span: Range<u64>) -> Result<(), StoreError> {
        self.settle(file, u64::MAX)?;
        self.memory.punch(file, span)
    }

    fn held(&self, file: ContentId) -> Result<u64, StoreError> {
        match self.far.get(&file) {
            Some(far) => Ok(far.size.div_ceil(PAGE).saturating_mul(PAGE)),
            None => self.memory.held(file),
        }
    }

    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        match (self.far.get(&file), side) {
            (Some(far), Side::Data) => Ok(Some(at).filter(|at| *at < far.size)),
            (Some(_), Side::Gap) => Ok(None),
            (None, side) => self.memory.next(file, at, side),
        }
    }

    fn space(&self) -> Space {
        self.memory.space()
    }

    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn remove(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.far.remove(&file);
        self.memory.remove(file)
    }
}

#[cfg(test)]
mod tests;
