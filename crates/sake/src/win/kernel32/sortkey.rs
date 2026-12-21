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
//! - 日本語 (日本) の地域 (932 の設定) では 0x5C (円記号として並ぶ) の主の重みが 07 9A。他の ASCII の文字の重みと
//!   キーの形は英語 (米国) と同じ (808 の日本語の環境で同じ guest/sortkey.c を測り、違ったのはこの一行だけ)。
//!
//! 0x00 は測っていない (扱わない使い方として止める)。932 の日本語 (日本) の地域の ASCII でない文字は主の重みだけを
//! 測った (sortkey/primary.rs)。キーは作らず、主の重みで順の決まる比べ方だけを答える。

use std::cmp::Ordering;

use crate::run::CodePage;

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

/// 日本語 (日本) の地域で英語 (米国) と違う重み (808 の日本語の環境の sortkey の測定)。
const JAPANESE_WEIGHTS: [(u8, Weight); 1] = [(b'\\', Weight::Primary([0x07, 0x9A]))];

/// 地域 (コードページの設定) での一文字の重み。
///
/// # 契約
/// - 後: 932 の設定で日本語の表にある文字はその重み、他は英語 (米国) の表の重み (表の外は測っていない) @test(sake::guests sortkey::the_default_host_matches_windows) @test(the_japanese_yen_sorts_where_measured)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる (表の外は測っていない)
#[flux_rs::sig(fn(u8, CodePage) -> Weight)]
fn weight(byte: u8, code_page: CodePage) -> Weight {
    let japanese = match code_page {
        CodePage::Japanese => JAPANESE_WEIGHTS.iter().find(|(measured, _)| *measured == byte).map(|(_, weight)| *weight),
        CodePage::Western => None,
    };
    japanese.unwrap_or_else(|| SORT_WEIGHTS.get(usize::from(byte)).copied().unwrap_or(Weight::Unmeasured))
}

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
#[flux_rs::sig(fn(&[u8], bool, CodePage) -> Option<Vec<u8>>)]
pub(super) fn sort_key(text: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Vec<u8>> {
    if let [byte] = text {
        return single_byte_key(*byte, ignore_case, code_page);
    }
    sort_key_general(text, ignore_case, code_page)
}

/// 一バイトのキーは途中のバッファを作らず、一度だけ確保する。
///
/// # 契約
/// - 拒む: 重みが未測定なら None
/// - 後: 主・大文字小文字・特別の重みを所定の順で組み立てて 00 で終える
///
/// 篩型で絞らない: 全ての u8 が入力になり、未測定の値は None で返す
#[flux_rs::sig(fn(u8, bool, CodePage) -> Option<Vec<u8>>)]
fn single_byte_key(byte: u8, ignore_case: bool, code_page: CodePage) -> Option<Vec<u8>> {
    const S: u8 = SEPARATOR;
    match weight(byte, code_page) {
        Weight::Unmeasured => None,
        Weight::Primary([a, b]) => Some(vec![a, b, S, S, S, S, 0]),
        Weight::Upper([a, b]) => Some(if ignore_case { vec![a, b, S, S, S, S, 0] } else { vec![a, b, S, S, UPPER, S, S, 0] }),
        Weight::Special([a, b]) => Some(vec![S, S, S, S, 0xFF, 0xFF, a, b, 0]),
    }
}

/// 任意の長さのバイト列から従来の手順でキーを作る。
///
/// # 契約
/// - 拒む: 未測定のバイトを含めば None
/// - 後: 測定済みの各重みを 01 で区切り、00 で終えたキー
#[flux_rs::sig(fn(&[u8], bool, CodePage) -> Option<Vec<u8>>)]
fn sort_key_general(text: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Vec<u8>> {
    let mut primary = Vec::new();
    let mut cases = Vec::new();
    let mut special = Vec::new();
    let mut counted: u16 = 0;
    for &byte in text {
        match weight(byte, code_page) {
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
/// - 拒む: 0x00 を含むか、英語 (米国) の地域で ASCII でないバイトを含むか、932 の日本語 (日本) の地域で ASCII でないバイトを含み主の重みで順が決まらなければ `None`
/// - 後: ASCII だけならキーのバイトの列の辞書順、他は主の重みの列の順 ([`primary::order`]) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(the_measured_pairs_order_like_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], &[u8], bool, CodePage) -> Option<Ordering>)]
pub(super) fn compare_keys(first: &[u8], second: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Ordering> {
    let ascii = first.iter().chain(second).all(|&byte| byte < 0x80);
    match (ascii, code_page) {
        (true, CodePage::Western | CodePage::Japanese) => compare_full_keys(first, second, ignore_case, code_page),
        (false, CodePage::Western) => None,
        (false, CodePage::Japanese) => {
            let (a, b) = (primary::primaries(first)?, primary::primaries(second)?);
            primary::order(&a.known, a.cut, &b.known, b.cut)
        }
    }
}

/// 二つの列を完全なキー (`sort_key`) のバイトの辞書順に比べる (ASCII だけの列の順)。
///
/// # 契約
/// - 拒む: どちらかのキーが作れなければ (0x00、英語 (米国) の地域の ASCII でないバイト) `None`
/// - 後: 二つのキーのバイトの列の辞書順 @test(sake::guests trialmisc::the_default_host_matches_windows) @kani(sort_order_follows_primary_weights)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], &[u8], bool, CodePage) -> Option<Ordering>)]
fn compare_full_keys(first: &[u8], second: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Ordering> {
    Some(sort_key(first, ignore_case, code_page)?.cmp(&sort_key(second, ignore_case, code_page)?))
}

mod primary;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{sort_key, sort_key_general};
    use crate::run::CodePage;

    #[test]
    fn single_byte_keys_match_the_general_encoder() {
        for code_page in [CodePage::Western, CodePage::Japanese] {
            for ignore_case in [false, true] {
                for byte in 0..=u8::MAX {
                    assert_eq!(sort_key(&[byte], ignore_case, code_page), sort_key_general(&[byte], ignore_case, code_page));
                }
            }
        }
    }

    /// 0x5C のキー: 英語 (米国) は 07 41、日本語 (日本) は 07 9A (guest/sortkey.golden と 808 の日本語の環境の測定)。
    /// 他の文字は同じ表。
    #[test]
    fn the_japanese_yen_sorts_where_measured() {
        assert_eq!(sort_key(b"\\", false, CodePage::Western), Some(vec![0x07, 0x41, 1, 1, 1, 1, 0]));
        assert_eq!(sort_key(b"\\", false, CodePage::Japanese), Some(vec![0x07, 0x9A, 1, 1, 1, 1, 0]));
        assert_eq!(sort_key(b"aB-", false, CodePage::Japanese), sort_key(b"aB-", false, CodePage::Western));
    }
}
