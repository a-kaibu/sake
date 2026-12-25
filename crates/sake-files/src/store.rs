//! ファイルの内容の置き場所。ブラウザやホストのファイルが持てるように、口だけを決める。

use std::collections::BTreeMap;

/// 置き場所の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// 空きが足りない。
    Full,
    /// それ以外の失敗。
    Failed,
}

/// ファイルの内容を番号で持つ置き場所。番号は一度使えば二度と使わない。
pub trait Store {
    /// 空の内容を作る。
    ///
    /// # 契約
    /// - 拒む: 作れなければ `StoreError`
    /// - 後: `file` の内容は空 @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 残った内容は読まれない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn create(&mut self, file: u64) -> Result<(), StoreError>;
    /// 内容の長さ。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: `file` の内容のバイト数 @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ失敗)
    #[flux_rs::spec(fn(&Self, u64) -> Result<u64, StoreError>)]
    fn size(&self, file: u64) -> Result<u64, StoreError>;
    /// `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `StoreError`
    /// - 後: 読んだ長さ。`out` の先頭がその内容で、短いのは内容の終わりだけ @test(contents_are_kept_as_written)
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 途中まで読むことがある
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (終わりより先なら 0)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: u64, at: u64, out: &mut [u8]) -> Result<usize, StoreError>;
    /// `at` へ書く。終わりより先なら、間は 0。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `StoreError`
    /// - 後: `at` からの内容が `data` @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで書くことがある
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: u64, at: u64, data: &[u8]) -> Result<(), StoreError>;
    /// 長さを変える。伸びた所は 0。
    ///
    /// # 契約
    /// - 拒む: 変えられなければ `StoreError`
    /// - 後: 長さは `size` で、前からあった所の内容は変わらない @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで変わることがある
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: u64, size: u64) -> Result<(), StoreError>;
    /// 内容を捨てる。
    ///
    /// # 契約
    /// - 拒む: 捨てられなければ `StoreError`
    /// - 後: `file` の内容は無い @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 残った内容は読まれない
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ失敗)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn remove(&mut self, file: u64) -> Result<(), StoreError>;
}

/// メモリの上の置き場所。全ての内容を合わせて `limit` バイトまで。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InMemory {
    files: BTreeMap<u64, Vec<u8>>,
    left: usize,
}

impl InMemory {
    /// 空の置き場所。
    ///
    /// # 契約
    /// - 後: 内容は無く、合わせて `limit` バイトまで置ける @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 上限はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(usize) -> Self)]
    pub const fn new(limit: usize) -> InMemory {
        InMemory { files: BTreeMap::new(), left: limit }
    }

    /// 内容の数。
    ///
    /// # 契約
    /// - 後: 作って、まだ捨てていない内容の数 @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn count(&self) -> usize {
        self.files.len()
    }

    /// 内容の長さを `size` にし、空きを合わせる。
    ///
    /// # 契約
    /// - 拒む: 内容が無ければ `StoreError::Failed`、上限を超えれば `StoreError::Full`
    /// - 後: 内容の長さは `size`。伸びた所は 0
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), StoreError>)]
    fn fit(&mut self, file: u64, size: u64) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let size = usize::try_from(size).map_err(|_| StoreError::Full)?;
        self.left = self.left.saturating_add(content.len()).checked_sub(size).ok_or(StoreError::Full)?;
        content.resize(size, 0);
        Ok(())
    }
}

impl Store for InMemory {
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn create(&mut self, file: u64) -> Result<(), StoreError> {
        self.files.insert(file, Vec::new());
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&Self, u64) -> Result<u64, StoreError>)]
    fn size(&self, file: u64) -> Result<u64, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        u64::try_from(content.len()).map_err(|_| StoreError::Failed)
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: u64, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        let rest = usize::try_from(at).ok().and_then(|at| content.get(at..)).unwrap_or_default();
        let count = rest.len().min(out.len());
        for (to, from) in out.iter_mut().zip(rest) {
            *to = *from;
        }
        Ok(count)
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: u64, at: u64, data: &[u8]) -> Result<(), StoreError> {
        let len = u64::try_from(data.len()).map_err(|_| StoreError::Full)?;
        let end = at.checked_add(len).ok_or(StoreError::Full)?;
        let size = self.size(file)?.max(end);
        self.fit(file, size)?;
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let place = usize::try_from(at).ok().and_then(|at| content.get_mut(at..)).ok_or(StoreError::Failed)?;
        for (to, from) in place.iter_mut().zip(data) {
            *to = *from;
        }
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: u64, size: u64) -> Result<(), StoreError> {
        self.fit(file, size)
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn remove(&mut self, file: u64) -> Result<(), StoreError> {
        let content = self.files.remove(&file).ok_or(StoreError::Failed)?;
        self.left = self.left.saturating_add(content.len());
        Ok(())
    }
}
