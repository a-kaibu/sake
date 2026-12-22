//! シェーダーの本体の語の並び。

use super::Stop;

/// 本体の語を前から読む。
#[derive(Clone, Copy, Debug)]
pub(super) struct Code<'a> {
    /// まだ読んでいない語。
    rest: &'a [u32],
    /// 読んだ語の数。
    read: u32,
}

impl<'a> Code<'a> {
    /// `rest` を先頭から読む。
    ///
    /// # 契約
    /// - 後: 読んだ語の数が 0 の並び
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&[u32]) -> Self)]
    pub(super) const fn new(rest: &'a [u32]) -> Self {
        Self { rest, read: 0 }
    }

    /// 次の語。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ [`Stop::Strange`] (Windows は本体の外を読む)
    /// - 後: 次の語 @kani(d3dcompiler_words)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    pub(super) fn next(&mut self) -> Result<u32, Stop> {
        let (&word, rest) = self.rest.split_first().ok_or(Stop::Strange)?;
        self.rest = rest;
        self.read = self.read.saturating_add(1);
        Ok(word)
    }

    /// 読んだ語の数。
    ///
    /// # 契約
    /// - 後: 先頭から読んだ語の数
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn read(&self) -> u32 {
        self.read
    }

    /// ここから `count` 語先の並び。
    ///
    /// # 契約
    /// - 拒む: 並びの終わりを越えれば [`Stop::Strange`] @kani(d3dcompiler_words)
    /// - 後: `count` 語を読んだ後の並び
    ///
    /// 篩型で絞らない: 数はどの値でも (終わりを越えるのを拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Result<Self, Stop>)]
    pub(super) fn after(&self, count: u32) -> Result<Self, Stop> {
        let rest = usize::try_from(count).ok().and_then(|count| self.rest.get(count..)).ok_or(Stop::Strange)?;
        Ok(Self { rest, read: self.read.saturating_add(count) })
    }

    /// ここから `count` 語。
    ///
    /// # 契約
    /// - 拒む: 並びの終わりを越えれば [`Stop::Strange`]
    /// - 後: 読んだ語
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (終わりを越えるのを拒む)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Vec<u32>, Stop>)]
    pub(super) fn take(&mut self, count: u32) -> Result<Vec<u32>, Stop> {
        let taken = usize::try_from(count).ok().and_then(|count| self.rest.get(..count)).ok_or(Stop::Strange)?.to_vec();
        *self = self.after(count)?;
        Ok(taken)
    }
}
