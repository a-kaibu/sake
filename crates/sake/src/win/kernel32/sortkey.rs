//! 並べ方のキー (kernel32 の `LCMapStringA` の LCMAP_SORTKEY) と、キーの順に比べる関数の重み。
//!
//! Windows 実機 (guest/sortkey.golden) で測った規則 (ASCII の 0x01 から 0x7F の文字だけ):
//! - 文字ごとの重みは三つの形: 主の重み (2 バイト)、主の重みと大文字の印、特別の重み (ハイフン・アポストロフィ・
//!   制御文字。主の重みを持たない)。表は build/sortkey.rs が golden から作る。
//! - キーは「主の重みを文字の順に並べたもの、01、(区別の重み: ASCII は無い)、01、大文字と小文字の重み、01、
//!   (余りの重み: ASCII は無い)、01、特別の重み、00」。
//! - 大文字と小文字の重みは主の重みを持つ文字ごとに大文字なら 12、他は 02 で、終わりの 02 を除く。NORM_IGNORECASE
//!   では空。
//! - 特別の重みは文字ごとに「FFFF からその前の主の重みを持つ文字の数を引いた 2 バイト (大きい方が先)、重みの 2 バイト」。
//! - キーの順はバイトの列の辞書順 (CompareStringA・lstrcmpiA の答え)。
//!
//! 0x00 と ASCII でないバイトは測っていない (扱わない使い方として止める)。

use std::cmp::Ordering;

/// 一文字の並べ方の重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Weight {
    /// 測っていない文字 (0x00)。
    Unmeasured,
    /// 主の重み (小文字・数字・記号)。
    Primary([u8; 2]),
    /// 主の重みと大文字の印。
    Upper([u8; 2]),
    /// 主の重みを持たない特別の重み。
    Special([u8; 2]),
}

include!(concat!(env!("OUT_DIR"), "/sortkey_table.rs"));

/// 大文字の印 (大文字と小文字の重み)。
const UPPER: u8 = 0x12;
/// 大文字でない文字の大文字と小文字の重み。
const LOWER: u8 = 0x02;
/// 区切り。
const SEPARATOR: u8 = 0x01;

/// バイトの列の並べ方のキー。
///
/// # 契約
/// - 拒む: 0x00 か 0x80 以上のバイトを含めば `None`
/// - 後: 主・区別・大文字と小文字・余り・特別の重みを 01 で区切り 00 で終えたキー (`ignore_case` なら大文字と小文字の重みは空) @test(sake::guests sortkey::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる (測っていない値は None)
#[flux_rs::sig(fn(&[u8], bool) -> Option<Vec<u8>>)]
pub(super) fn sort_key(text: &[u8], ignore_case: bool) -> Option<Vec<u8>> {
    let mut primary = Vec::new();
    let mut cases = Vec::new();
    let mut special = Vec::new();
    let mut counted: u16 = 0;
    for &byte in text {
        match SORT_WEIGHTS.get(usize::from(byte)).copied().unwrap_or(Weight::Unmeasured) {
            Weight::Unmeasured => return None,
            Weight::Primary(weight) => {
                primary.extend_from_slice(&weight);
                cases.push(LOWER);
                counted = counted.saturating_add(1);
            }
            Weight::Upper(weight) => {
                primary.extend_from_slice(&weight);
                cases.push(UPPER);
                counted = counted.saturating_add(1);
            }
            Weight::Special(weight) => {
                special.extend_from_slice(&u16::MAX.saturating_sub(counted).to_be_bytes());
                special.extend_from_slice(&weight);
            }
        }
    }
    if ignore_case {
        cases.clear();
    }
    while cases.last() == Some(&LOWER) {
        cases.pop();
    }
    let mut key = primary;
    key.push(SEPARATOR);
    key.push(SEPARATOR);
    key.extend_from_slice(&cases);
    key.push(SEPARATOR);
    key.push(SEPARATOR);
    key.extend_from_slice(&special);
    key.push(0);
    Some(key)
}

/// 二つの列をキーの順に比べる。
///
/// # 契約
/// - 拒む: どちらかが [`sort_key`] の拒むバイトを含めば `None`
/// - 後: キーのバイトの列の辞書順 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], &[u8], bool) -> Option<Ordering>)]
pub(super) fn compare_keys(first: &[u8], second: &[u8], ignore_case: bool) -> Option<Ordering> {
    Some(sort_key(first, ignore_case)?.cmp(&sort_key(second, ignore_case)?))
}

#[cfg(kani)]
mod proofs;
