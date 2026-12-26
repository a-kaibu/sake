//! シェーダーの入れ物の区画の中身を、位置を確かめながら読む。

use sake_save::Save;

/// 記録の並ぶ表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    /// 先頭の位置。
    pub at: u32,
    /// 記録の一つのバイト数。
    pub stride: u32,
}

/// 区画の中身。位置は全て中身の先頭から数える。
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    /// 中身。
    bytes: &'a [u8],
    /// 入れ物の先頭から中身の先頭まで。
    start: u32,
}

/// 入れ物の先頭から数えた、文字列や初期値の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Place(pub u32);

impl<'a> Body<'a> {
    /// 入れ物の `start` バイト目から始まる中身 `bytes`。
    #[must_use]
    pub const fn new(bytes: &'a [u8], start: u32) -> Self {
        Self { bytes, start }
    }

    /// 中身のバイト数。
    #[must_use]
    pub const fn size(&self) -> usize {
        self.bytes.len()
    }

    /// `at` からの `N` 語。
    ///
    /// # 契約
    /// - 拒む: 一部でも中身の外なら `None`
    /// - 後: リトルエンディアンの `N` 語 @test(sake::guests d3dreflect::the_default_host_matches_windows) @kani(d3dcompiler_body_words)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
    #[must_use]
    pub fn words<const N: usize>(&self, at: u32) -> Option<[u32; N]> {
        let mut rest = self.bytes.get(usize::try_from(at).ok()?..)?;
        let mut words = [0; N];
        for word in &mut words {
            let (head, tail) = rest.split_first_chunk::<4>()?;
            *word = u32::from_le_bytes(*head);
            rest = tail;
        }
        Some(words)
    }

    /// `at` の 1 語。
    ///
    /// # 契約
    /// - 拒む: 一部でも中身の外なら `None`
    /// - 後: リトルエンディアンの 1 語 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
    #[must_use]
    pub fn word(&self, at: u32) -> Option<u32> {
        let [word] = self.words(at)?;
        Some(word)
    }

    /// 表の `index` 番目の記録の位置。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `at + stride * index` @kani(d3dcompiler_body_entries)
    ///
    /// 篩型で絞らない: 位置はどの値でも (あふれを拒むのが仕事)
    #[must_use]
    pub const fn entry(Table { at, stride }: Table, index: u32) -> Option<u32> {
        match index.checked_mul(stride) {
            Some(offset) => at.checked_add(offset),
            None => None,
        }
    }

    /// `at` の文字列か値の、入れ物の中の位置。
    ///
    /// # 契約
    /// - 拒む: 中身の外なら `None`
    /// - 後: 入れ物の先頭から数えた位置 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
    pub fn place(&self, at: u32) -> Option<Place> {
        self.bytes.get(usize::try_from(at).ok()?)?;
        self.start.checked_add(at).map(Place)
    }

    /// `at` から終わりの 0 の前までの文字列。
    ///
    /// # 契約
    /// - 拒む: 中身の外から始まるか、終わりの 0 が無ければ `None`
    /// - 後: 0 を含まないバイト列 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
    #[must_use]
    pub fn text(&self, at: u32) -> Option<&'a [u8]> {
        let rest = self.bytes.get(usize::try_from(at).ok()?..)?;
        let end = rest.iter().position(|&byte| byte == 0)?;
        rest.get(..end)
    }
}
