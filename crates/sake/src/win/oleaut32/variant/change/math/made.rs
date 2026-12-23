//! VARIANT の計算の答えと、答えの置き場所に書くバイト。
//!
//! 全て Windows 実機 (guest/varspot.golden) で測った。前に入っていた値は放さず、書かないバイトは元のまま残る。

use super::super::DECIMAL;
use super::super::decimal::Decimal;
use crate::win::oleaut32::answer::S_OK;

#[cfg(kani)]
mod proofs;

/// 計算の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Made {
    /// VARIANT の始めに書く、種類の語と予約の語。
    pub(super) head: Vec<u8>,
    /// 中身の始めに書くバイト。
    pub(super) data: Vec<u8>,
    /// HRESULT。
    pub(super) answer: u32,
}

impl Made {
    /// 種類 `kind` と、値の幅の `data`。
    ///
    /// # 契約
    /// - 後: 種類の 2 バイトと値だけを書く @test(sake::guests varspot::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (バイトに分けるだけ)
    #[flux_rs::spec(fn(u16, &[u8]) -> Made)]
    pub(super) fn value(kind: u16, data: &[u8]) -> Made {
        Made { head: kind.to_le_bytes().to_vec(), data: data.to_vec(), answer: S_OK }
    }

    /// 種類 `kind` の 0 (VT_EMPTY との積)。
    ///
    /// # 契約
    /// - 後: 中身の 8 バイト全てを 0 にする @test(sake::guests varspot::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類はどの値でも (バイトに分けるだけ)
    #[flux_rs::spec(fn(u16) -> Made)]
    pub(super) fn zero(kind: u16) -> Made {
        Made::value(kind, &[0; 8])
    }

    /// VARIANT の四語 `words` の全て。
    ///
    /// # 契約
    /// - 後: 16 バイト全てを書く @kani(oleaut_made_words) @test(sake::guests varspot::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (バイトに分けるだけ)
    #[flux_rs::spec(fn([u32; 4]) -> Made)]
    pub(super) fn whole([kind, spare, low, high]: [u32; 4]) -> Made {
        let pair = |first: u32, second: u32| (u64::from(second) << 32 | u64::from(first)).to_le_bytes().to_vec();
        Made { head: pair(kind, spare), data: pair(low, high), answer: S_OK }
    }

    /// DECIMAL の答え。
    ///
    /// # 契約
    /// - 後: 16 バイト全てを書く @test(sake::guests vardecs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Decimal) -> Made)]
    pub(super) fn decimal(value: Decimal) -> Made {
        Made::whole(value.words(DECIMAL))
    }

    /// 種類の語を 32 ビットで書く。
    ///
    /// # 契約
    /// - 後: 一つ目の予約の語も 0 にする @test(sake::guests varspot::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Made)]
    pub(super) fn wide(mut self) -> Made {
        self.head.resize(4, 0);
        self
    }

    /// 失敗の HRESULT `answer`。中身の始めに途中の値 `data` が残る。
    ///
    /// # 契約
    /// - 後: 種類の語を 32 ビットの 0 にする @test(sake::guests varspot::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (返すだけ)
    #[flux_rs::spec(fn(u32, &[u8]) -> Made)]
    pub(super) fn failure(answer: u32, data: &[u8]) -> Made {
        Made { head: vec![0; 4], data: data.to_vec(), answer }
    }
}
