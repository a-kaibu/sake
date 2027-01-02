//! ファイルの内容の置き場所。ブラウザやホストのファイルが持てるように、口だけを決める。

mod memory;
mod outside;

use std::ops::Range;

pub use self::memory::InMemory;
pub use self::outside::{Borrowed, Key, Origin, Outside};
pub(crate) use self::memory::split;

/// 置き場所の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// 空きが足りない。
    Full,
    /// それ以外の失敗。
    Failed,
}

/// 内容のうち、置いてある所か、隙間か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 置いてある所。
    Data,
    /// 書いたことの無い、読めば 0 の所。
    Gap,
}

/// 置き場所の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    /// 置ける全てのバイト数。
    pub total: u64,
    /// 残りのバイト数。
    pub free: u64,
}

/// 置き場所の中の、一つの内容の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentId(u64);

impl ContentId {
    /// `number` 番の内容。
    ///
    /// # 契約
    /// - 後: 同じ番号なら同じ内容を指す @test(contents_are_kept_as_written)
    #[must_use]
    pub const fn new(number: u64) -> ContentId {
        ContentId(number)
    }
}

/// ファイルの内容を番号で持つ置き場所。番号は一度使えば二度と使わない。
pub trait Store {
    /// 空の内容を作る。
    ///
    /// # 契約
    /// - 拒む: 作れなければ `StoreError`
    /// - 後: `file` の内容は空 @test(contents_are_kept_as_written)
    /// - 失敗: 変えうる self — 残った内容は読まれない
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn create(&mut self, file: ContentId) -> Result<(), StoreError>;
    /// 内容の長さ。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: `file` の内容のバイト数 @test(contents_are_kept_as_written)
    fn size(&self, file: ContentId) -> Result<u64, StoreError>;
    /// `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `StoreError`
    /// - 後: 読んだ長さ。`out` の先頭がその内容で、短いのは内容の終わりだけ @test(contents_are_kept_as_written)
    /// - 失敗: 変えうる self, out — 途中まで読むことがある
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError>;
    /// `at` へ書く。終わりより先なら、間は 0。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `StoreError`
    /// - 後: `at` からの内容が `data` @test(contents_are_kept_as_written)
    /// - 失敗: 変えうる self — 途中まで書くことがある
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError>;
    /// 長さを変える。伸びた所は 0。
    ///
    /// # 契約
    /// - 拒む: 変えられなければ `StoreError`
    /// - 後: 長さは `size` で、前からあった所の内容は変わらない @test(contents_are_kept_as_written)
    /// - 失敗: 変えうる self — 途中まで変わることがある
    #[flux_rs::spec(fn(&mut Self, ContentId, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError>;
    /// `span` の塊を、書かないまま取っておく。取っておいた塊は、読めば 0 で、[`Side::Data`] に数えない。もう取っておいた塊は、
    /// 0 の置いてある所になる (Linux の tmpfs と同じ)。`grow` なら、長さを `span` の終わりまで伸ばす。
    ///
    /// # 契約
    /// - 拒む: 空きが足りなければ `StoreError::Full`
    /// - 後: 内容は変わらず、`held` は `span` の塊を数える。`grow` なら長さは `span` の終わり以上 @test(reserved_and_punched_contents_match_a_model)
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: ContentId, span: Range<u64>, grow: bool) -> Result<(), StoreError>;
    /// `span` を 0 にする。全体が入る塊は、置くのをやめる。長さは変えない。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: `span` は 0 と読め、他の内容と長さは変わらない @test(reserved_and_punched_contents_match_a_model)
    /// - 失敗: 変えうる self — 途中まで変わることがある
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>) -> Result<(), StoreError>)]
    fn punch(&mut self, file: ContentId, span: Range<u64>) -> Result<(), StoreError>;
    /// 内容を置いている所の大きさ。隙間は数えない。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: 置いている塊のバイト数 @test(gaps_take_no_room)
    fn held(&self, file: ContentId) -> Result<u64, StoreError>;
    /// `at` から後の、最初の `side` の位置。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: 内容の長さより前にある、最初の `side` の位置。無ければ `None` @test(gaps_take_no_room)
    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError>;
    /// 置き場所の大きさと残り。
    ///
    /// # 契約
    /// - 後: 残りは全体以下 @test(gaps_take_no_room)
    fn space(&self) -> Space;
    /// 内容を捨てる。
    ///
    /// # 契約
    /// - 拒む: 捨てられなければ `StoreError`
    /// - 後: `file` の内容は無い @test(contents_are_kept_as_written)
    /// - 失敗: 変えうる self — 残った内容は読まれない
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn remove(&mut self, file: ContentId) -> Result<(), StoreError>;
}

/// 内容を置く塊の大きさ。
pub(crate) const PAGE_LEN: usize = 1 << sake_guestmem::PAGE_BITS;
pub(crate) const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;
