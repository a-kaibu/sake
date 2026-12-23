//! `RTL_CRITICAL_SECTION` と、待たせたセクションの記録 (`RTL_CRITICAL_SECTION_DEBUG`) の、番地の幅ごとの形。

use crate::win::word::Word;

/// 記録の置き場 (初めてスレッドが待つときに互換層がシステムの範囲に取る) の記録の数。
/// 置き場の先頭の二つの語は記録をつなぐ列の頭 (LIST_ENTRY)、続いて記録が並ぶ。
pub(super) const RECORDS: u32 = 1024;

/// 番地の幅 `Word` の構造の形。
///
/// `RTL_CRITICAL_SECTION` は DebugInfo (番地)、LockCount、RecursionCount (4 バイトずつ)、OwningThread、LockSemaphore、SpinCount (番地の幅)。
/// `RTL_CRITICAL_SECTION_DEBUG` は Type (番地の幅に揃えた 16 ビット)、CriticalSection、ProcessLocksList (Flink・Blink)、EntryCount、
/// ContentionCount、Flags、予備 (4 バイトずつ)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape(pub(super) Word);

impl Shape {
    /// LockCount の位置 (RecursionCount がすぐ後ろ)。
    ///
    /// # 契約
    /// - 後: 番地一つの後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 8})]
    pub(super) const fn lock_count(self) -> u32 {
        self.0.len()
    }

    /// SpinCount の位置。
    ///
    /// # 契約
    /// - 後: 構造の最後の語 @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 32})]
    pub(super) const fn spin_count(self) -> u32 {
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
    pub(super) const fn blink(self) -> u32 {
        self.0.len()
    }

    /// 記録の ProcessLocksList の位置。置き場の列の頭の長さでもある。
    ///
    /// # 契約
    /// - 後: 番地二つの後ろ @kani(section_shape)
    #[flux_rs::spec(fn(Self) -> u32{at: at <= 16})]
    pub(super) const fn links(self) -> u32 {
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

    /// 置き場の大きさ (列の頭と記録を収めるページの倍数)。
    ///
    /// # 契約
    /// - 後: 全ての記録の終わりより短くない最も小さいページの倍数 @kani(section_shape)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数で、証明が値を確かめる
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn pool_len(self) -> u32 {
        RECORDS.saturating_mul(self.record_len()).saturating_add(self.links()).div_ceil(0x1000).saturating_mul(0x1000)
    }

    /// 置き場 `pool` の `slot` 番目の記録のアドレス。
    ///
    /// # 契約
    /// - 拒む: `slot` が記録の数以上か、アドレスが 32 ビットに収まらなければ `None`
    /// - 後: 列の頭の後ろの `slot` 番目 @kani(section_shape)
    ///
    /// 篩型で絞らない: 置き場のアドレスはゲストが決める (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub(super) const fn record_at(self, pool: u32, slot: u32) -> Option<u32> {
        if slot >= RECORDS {
            return None;
        }
        match (pool.checked_add(self.links()), slot.checked_mul(self.record_len())) {
            (Some(first), Some(offset)) => first.checked_add(offset),
            (None, _) | (_, None) => None,
        }
    }

    /// 置き場 `pool` の記録のアドレス `address` の番号。
    ///
    /// # 契約
    /// - 拒む: 最初の記録より前なら `None`
    /// - 後: [`Shape::record_at`] の逆 @kani(section_shape)
    ///
    /// 篩型で絞らない: アドレスはどの値でも (前なら断る)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub(super) const fn slot_of(self, pool: u32, address: u32) -> Option<u32> {
        match address.checked_sub(pool) {
            Some(offset) => match offset.checked_sub(self.links()) {
                Some(offset) => offset.checked_div(self.record_len()),
                None => None,
            },
            None => None,
        }
    }

    /// 語の並び `words` と、その後ろの 4 バイトの欄 `fields` のバイト列。
    ///
    /// # 契約
    /// - 後: 語は番地の幅、欄は 4 バイトで、小さい端から @kani(section_images)
    ///
    /// 篩型で絞らない: 値はどれでも (並べるだけ)
    #[flux_rs::spec(fn(Self, &[u64], &[u32], &[u64]) -> Vec<u8>)]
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
    #[flux_rs::spec(fn(Self, u32) -> Vec<u8>)]
    pub(super) fn section(self, spin: u32) -> Vec<u8> {
        self.image(&[self.0.ones()], &[u32::MAX, 0], &[0, 0, u64::from(spin)])
    }

    /// 全て 0 の構造 (DeleteCriticalSection が残す)。
    ///
    /// # 契約
    /// - 後: 構造の長さの 0 @kani(section_images)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数で、証明が値を確かめる
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub(super) fn deleted(self) -> Vec<u8> {
        self.image(&[0], &[0, 0], &[0, 0, 0])
    }

    /// 初めてスレッドが待ったセクション `cs` の記録 (Type 0、CriticalSection、列のつなぎ `flink`・`blink`、EntryCount 0、ContentionCount 1、
    /// Flags 0)。
    ///
    /// # 契約
    /// - 後: 記録の全てのバイト (32 か 48) @kani(section_images)
    ///
    /// 篩型で絞らない: アドレスはどの値でも (書くだけ)
    #[flux_rs::spec(fn(Self, u32, u32, u32) -> Vec<u8>)]
    pub(super) fn record(self, cs: u32, flink: u32, blink: u32) -> Vec<u8> {
        self.image(&[0, u64::from(cs), u64::from(flink), u64::from(blink)], &[0, 1, 0, 0], &[])
    }

    /// 全て 0 の記録 (置き場へ返す記録)。
    ///
    /// # 契約
    /// - 後: 記録の長さの 0 @kani(section_images)
    ///
    /// 篩型で絞らない: 長さは幅ごとの定数で、証明が値を確かめる
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub(super) fn cleared(self) -> Vec<u8> {
        self.image(&[0; 4], &[0; 4], &[])
    }
}
