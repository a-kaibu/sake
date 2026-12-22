//! シェーダーの入れ物の区画の中身を、位置を確かめながら読む。

/// 区画の中身。位置は全て中身の先頭から数える。
#[derive(Clone, Copy, Debug)]
pub(super) struct Body<'a> {
    /// 中身。
    bytes: &'a [u8],
    /// 入れ物の先頭から中身の先頭まで。
    start: u32,
}

/// 入れ物の先頭から数えた、文字列や初期値の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place(pub(super) u32);

impl<'a> Body<'a> {
    /// 入れ物の `start` バイト目から始まる中身 `bytes`。
    ///
    /// # 契約
    /// - 後: 渡されたとおりの中身
    ///
    /// 篩型で絞らない: 位置はどの値でも (読むときに確かめる)
    #[flux_rs::spec(fn(&[u8], u32) -> Self)]
    pub(super) const fn new(bytes: &'a [u8], start: u32) -> Self {
        Self { bytes, start }
    }

    /// 中身のバイト数。
    ///
    /// # 契約
    /// - 後: 中身のバイト数
    ///
    /// 篩型で絞らない: 引数はどの値でも (長さを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(super) const fn size(&self) -> usize {
        self.bytes.len()
    }

    /// `at` からの `N` 語。
    ///
    /// # 契約
    /// - 拒む: 一部でも中身の外なら `None`
    /// - 後: リトルエンディアンの `N` 語 @test(sake::guests d3dreflect::the_default_host_matches_windows) @kani(d3dcompiler_body_words)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
    #[flux_rs::spec(fn(&Self, u32) -> Option<[u32; _]>)]
    pub(super) fn words<const N: usize>(&self, at: u32) -> Option<[u32; N]> {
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
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn word(&self, at: u32) -> Option<u32> {
        let [word] = self.words(at)?;
        Some(word)
    }

    /// 先頭が `table` にある表の、`stride` バイトごとの `index` 番目の記録の位置。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `table + stride * index` @kani(d3dcompiler_body_entries)
    ///
    /// 篩型で絞らない: 位置はどの値でも (あふれを拒むのが仕事)
    #[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
    pub(super) const fn entry(table: u32, stride: u32, index: u32) -> Option<u32> {
        match index.checked_mul(stride) {
            Some(offset) => table.checked_add(offset),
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
    #[flux_rs::spec(fn(&Self, u32) -> Option<Place>)]
    pub(super) fn place(&self, at: u32) -> Option<Place> {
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
    #[flux_rs::spec(fn(&Self, u32) -> Option<&[u8]>)]
    pub(super) fn text(&self, at: u32) -> Option<&'a [u8]> {
        let rest = self.bytes.get(usize::try_from(at).ok()?..)?;
        let end = rest.iter().position(|&byte| byte == 0)?;
        rest.get(..end)
    }
}
