//! ANSI の文字列の cp932 の区切り。
//!
//! GDI の ANSI 版は lead byte (0x81-0x9F・0xE0-0xFC) に続くバイトを、その値が trail byte の
//! 範囲になくても 2 バイト目として消費する (実機プローブ)。ここでは幅やフォントの規則を持たず、
//! バイト列を文字の単位に分けるだけにする。

/// cp932 の文字の単位。1 バイトか、lead byte と続く 1 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    first: u8,
    trail: Option<u8>,
}

impl Unit {
    /// この単位のバイト数 (1 か 2)。
    ///
    /// # 契約
    /// - 後: バイト数 @test(sake::guests gditext::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> usize)]
    pub const fn byte_len(self) -> usize {
        if self.trail.is_some() { 2 } else { 1 }
    }

    /// 2 バイトの単位か。
    ///
    /// # 契約
    /// - 後: lead byte と続くバイトの対なら true @test(sake::guests gditext::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub const fn is_double(self) -> bool {
        self.trail.is_some()
    }

    /// 先頭のバイト。
    ///
    /// # 契約
    /// - 後: 先頭のバイト @test(sake::guests gditext::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u8)]
    pub const fn first(self) -> u8 {
        self.first
    }

    /// 2 バイト目。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 2 バイトの単位ならそのバイト、1 バイトなら `None` @test(sake::guests gdifont::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> Option<u8>)]
    pub const fn trail(self) -> Option<u8> {
        self.trail
    }
}

/// cp932 のバイト列を文字の単位に分ける。
///
/// # 契約
/// - 後: 先頭から、lead byte と続くバイトを 1 単位にした反復子 @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Units)]
pub fn units(bytes: &[u8]) -> Units<'_> {
    Units { bytes: bytes.iter() }
}

/// cp932 のバイト列の文字の単位の反復子 ([`units`])。ヒープに割り当てずに先頭から読む。
#[derive(Clone, Debug)]
pub struct Units<'a> {
    /// まだ読んでいないバイト。
    bytes: std::slice::Iter<'a, u8>,
}

impl Iterator for Units<'_> {
    type Item = Unit;

    /// 次の文字の単位。
    ///
    /// # 契約
    /// - 後: 残りが無ければ `None`。lead byte なら直後のバイトと組にし (範囲外の値でも消費する)、末尾の lead byte は単独で返す @test(sake::guests gditext::the_default_host_matches_windows)
    /// - 変える: self.bytes
    ///
    /// 篩型で絞らない: バイトはどの値でも (lead byte かを表で決めるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<Unit>)]
    fn next(&mut self) -> Option<Unit> {
        let first = *self.bytes.next()?;
        let trail = if is_lead(first) { self.bytes.next().copied() } else { None };
        Some(Unit { first, trail })
    }
}

/// lead byte か (cp932 の 0x81-0x9F と 0xE0-0xFC)。
///
/// # 契約
/// - 後: lead byte なら true @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gditext::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub const fn is_lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// trail byte の範囲か (0x40-0x7E・0x80-0xFC)。文字列の区切りではなく、GetCharWidth32A の
/// 番号のように正しい対を確かめる場面で使う。
///
/// # 契約
/// - 後: trail byte の範囲なら true @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gditext::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub const fn is_trail(byte: u8) -> bool {
    matches!(byte, 0x40..=0x7E | 0x80..=0xFC)
}
