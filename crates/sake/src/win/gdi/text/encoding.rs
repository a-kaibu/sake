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
    /// - 前: なし
    /// - 後: バイト数 @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn byte_len(self) -> usize {
        if self.trail.is_some() { 2 } else { 1 }
    }

    /// 2 バイトの単位か。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: lead byte と続くバイトの対なら true @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn is_double(self) -> bool {
        self.trail.is_some()
    }

    /// 先頭のバイト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 先頭のバイト @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn first(self) -> u8 {
        self.first
    }

    /// 2 バイト目。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 2 バイトの単位ならそのバイト、1 バイトなら `None` @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn trail(self) -> Option<u8> {
        self.trail
    }
}

/// cp932 のバイト列を文字の単位に分ける反復子。
pub struct Units<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Iterator for Units<'_> {
    type Item = Unit;

    fn next(&mut self) -> Option<Unit> {
        let first = *self.bytes.get(self.at)?;
        // lead byte に続くバイトは、trail byte の範囲を確かめずに 2 バイト目として消費する。
        let has_trail = is_lead(first) && self.at < self.bytes.len().saturating_sub(1);
        let trail = if has_trail { Some(self.bytes.get(self.at.saturating_add(1)).copied().unwrap_or_default()) } else { None };
        self.at = self.at.saturating_add(if has_trail { 2 } else { 1 });
        Some(Unit { first, trail })
    }
}

/// cp932 のバイト列を文字の単位に分ける。
///
/// # 契約
/// - 前: なし
/// - 後: 先頭から、lead byte と続くバイトを 1 単位にした反復子 @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
pub fn units(bytes: &[u8]) -> Units<'_> {
    Units { bytes, at: 0 }
}

/// lead byte か (cp932 の 0x81-0x9F と 0xE0-0xFC)。
///
/// # 契約
/// - 前: なし
/// - 後: lead byte なら true @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
#[must_use]
pub fn is_lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// trail byte の範囲か (0x40-0x7E・0x80-0xFC)。文字列の区切りではなく、GetCharWidth32A の
/// 番号のように正しい対を確かめる場面で使う。
///
/// # 契約
/// - 前: なし
/// - 後: trail byte の範囲なら true @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
#[must_use]
pub fn is_trail(byte: u8) -> bool {
    matches!(byte, 0x40..=0x7E | 0x80..=0xFC)
}
