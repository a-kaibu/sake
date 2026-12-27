//! `RTL_CRITICAL_SECTION` と、待たせたセクションの記録 (`RTL_CRITICAL_SECTION_DEBUG`) の、番地の幅ごとの形。

use crate::win::word::Word;
use sake_kernel32_core::critical::Pool;

/// 番地の幅 `Word` の構造の形。
///
/// `RTL_CRITICAL_SECTION` は DebugInfo (番地)、LockCount、RecursionCount (4 バイトずつ)、OwningThread、LockSemaphore、SpinCount (番地の幅)。
/// `RTL_CRITICAL_SECTION_DEBUG` は Type (番地の幅に揃えた 16 ビット)、CriticalSection、ProcessLocksList (Flink・Blink)、EntryCount、
/// ContentionCount、Flags、予備 (4 バイトずつ)。
#[derive(Clone, Copy, Debug)]
pub struct Shape(Word);

impl Shape {
    /// 番地の幅が `word` のプログラムの並び。
    ///
    /// 篩型で絞らない: 幅はどちらでも (並びを選ぶだけ)
    #[must_use]
    pub const fn of(word: Word) -> Self {
        Self(word)
    }

    /// 番地の幅。
    #[must_use]
    pub const fn word(self) -> Word {
        self.0
    }

    /// LockCount の位置 (RecursionCount がすぐ後ろ)。
    ///
    /// # 契約
    /// - 後: 番地一つの後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 8})]
    #[must_use]
    pub const fn lock_count(self) -> u32 {
        self.0.size()
    }

    /// SpinCount の位置。
    ///
    /// # 契約
    /// - 後: 構造の最後の語 @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 32})]
    #[must_use]
    pub const fn spin_count(self) -> u32 {
        match self.0 {
            Word::Narrow => 20,
            Word::Wide => 32,
        }
    }

    /// LIST_ENTRY の Blink の位置 (Flink は 0)。
    ///
    /// # 契約
    /// - 後: 番地一つの後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 8})]
    #[must_use]
    pub const fn blink(self) -> u32 {
        self.0.size()
    }

    /// 記録の ProcessLocksList の位置。置き場の列の頭の長さでもある。
    ///
    /// # 契約
    /// - 後: 番地二つの後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 16})]
    #[must_use]
    pub const fn links(self) -> u32 {
        match self.0 {
            Word::Narrow => 8,
            Word::Wide => 16,
        }
    }

    /// 記録の ContentionCount の位置。
    ///
    /// # 契約
    /// - 後: 番地四つと EntryCount の後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 36})]
    pub(super) const fn contentions(self) -> u32 {
        match self.0 {
            Word::Narrow => 20,
            Word::Wide => 36,
        }
    }

    /// 記録の大きさ。
    ///
    /// # 契約
    /// - 後: 番地四つと 4 バイトの欄四つ (32 バイトか 48 バイト) @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{len: len > 0 && len <= 48})]
    pub(super) const fn record_len(self) -> u32 {
        match self.0 {
            Word::Narrow => 32,
            Word::Wide => 48,
        }
    }

    /// 記録の置き場の形 (計算は `sake_kernel32_core::critical`)。
    ///
    /// # 契約
    /// - 後: この幅の列の頭と記録の長さ @kani(section_shape)
    ///
    /// 篩型で絞らない: 二つの幅のどちらか
    pub(super) const fn pool(self) -> Pool {
        Pool { links: self.links(), record_len: self.record_len() }
    }

    /// 語の並び `words` と、その後ろの 4 バイトの欄 `fields` のバイト列。
    ///
    /// # 契約
    /// - 後: 語は番地の幅、欄は 4 バイトで、小さい端から @kani(section_images)
    ///
    /// 篩型で絞らない: 値はどれでも (並べるだけ)
    fn image(self, words: &[u64], fields: &[u32], rest: &[u64]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(48);
        self.push_words(&mut bytes, words);
        for field in fields {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        self.push_words(&mut bytes, rest);
        bytes
    }

    /// `bytes` の後ろに `words` を番地の幅で足す。
    ///
    /// # 契約
    /// - 後: 一つの語は小さい端から 4 バイトか 8 バイト @kani(section_images)
    /// - 変える: bytes
    ///
    /// 篩型で絞らない: 値はどれでも (狭い語は下の 4 バイト)
    #[flux_rs::spec(fn(Self, &mut Vec<u8>, &[u64]))]
    fn push_words(self, bytes: &mut Vec<u8>, words: &[u64]) {
        for word in words {
            let [a, b, c, d, e, f, g, h] = word.to_le_bytes();
            match self.0 {
                Word::Narrow => bytes.extend_from_slice(&[a, b, c, d]),
                Word::Wide => bytes.extend_from_slice(&[a, b, c, d, e, f, g, h]),
            }
        }
    }

    /// 初期化した構造 (DebugInfo は記録なしの印、LockCount は -1、RecursionCount・OwningThread・LockSemaphore は 0、SpinCount は `spin`)。
    ///
    /// # 契約
    /// - 後: 構造の全てのバイト (24 か 40) @kani(section_images)
    ///
    /// 篩型で絞らない: 回る回数の欄はどの値でも (写すだけ)
    #[must_use]
    pub fn section(self, spin: u32) -> Vec<u8> {
        self.image(&[self.0.ones()], &[u32::MAX, 0], &[0, 0, u64::from(spin)])
    }

    /// 全て 0 の構造 (DeleteCriticalSection が残す)。
    ///
    /// # 契約
    /// - 後: 構造の長さの 0 @kani(section_images)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数で、証明が値を確かめる
    #[must_use]
    pub fn deleted(self) -> Vec<u8> {
        self.image(&[0], &[0, 0], &[0, 0, 0])
    }

    /// 初めてスレッドが待ったセクション `cs` の記録 (Type 0、CriticalSection、列のつなぎ `flink`・`blink`、EntryCount 0、ContentionCount 1、
    /// Flags 0)。
    ///
    /// # 契約
    /// - 後: 記録の全てのバイト (32 か 48) @kani(section_images)
    ///
    /// 篩型で絞らない: アドレスはどの値でも (書くだけ)
    pub(super) fn record(self, cs: u32, flink: u32, blink: u32) -> Vec<u8> {
        self.image(&[0, u64::from(cs), u64::from(flink), u64::from(blink)], &[0, 1, 0, 0], &[])
    }

    /// 全て 0 の記録 (置き場へ返す記録)。
    ///
    /// # 契約
    /// - 後: 記録の長さの 0 @kani(section_images)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数で、証明が値を確かめる
    #[must_use]
    pub fn cleared(self) -> Vec<u8> {
        self.image(&[0; 4], &[0; 4], &[])
    }
}
