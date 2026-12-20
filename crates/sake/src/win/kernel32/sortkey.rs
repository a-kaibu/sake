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
//! - 日本語 (日本) の地域の 2 バイトの文字 (guest/sortkeyja.ja-golden、808 の日本語の環境で体験版 206195984562 の注釈の行の
//!   文字を測った) は三つの形: 漢字は主の重みだけ、全角の記号は主の重みと幅の重み (大文字と小文字の重みの欄に 03)、かなは
//!   主の重みと区別の重み (濁音は 05、他は 02) と余りの重み。区別の重みは文字ごとに 02 か 05 で、終わりの 02 を除く。
//! - 余りの重みはかなを含む列だけにあり、「かなごとの大きさの重み (小さいかなは C4、他は C6。終わりの C6 を除く)、FF、02、
//!   かなごとの種類の重み (カタカナは C4、ひらがなは E4。終わりの E4 を除く)、FF、FF」。
//! - NORM_IGNORECASE は大文字の印 12 だけを 02 にし、幅の重み 03 は残す。
//!
//! 0x00、表に無い 2 バイトの文字、英語 (米国) の地域の 0x80 以上のバイト、日本語の地域の 1 バイトの 0x80 以上の文字は
//! 測っていない (扱わない使い方として止める)。

use std::cmp::Ordering;

use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932;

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
    /// 主の重みと幅の重み 03 (全角の記号)。
    Wide([u8; 2]),
    /// かな。
    Kana(Kana),
}

/// かなの重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kana {
    /// 主の重み (清音と濁音で同じ)。
    pub(super) primary: [u8; 2],
    /// 濁点。
    pub(super) voicing: Voicing,
    /// 大きさ。
    pub(super) size: KanaSize,
    /// ひらがなかカタカナか。
    pub(super) script: Script,
}

/// かなの濁点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Voicing {
    /// 清音 (区別の重み 02)。
    Plain,
    /// 濁音 (区別の重み 05)。
    Voiced,
}

/// かなの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KanaSize {
    /// 普通の大きさ (余りの重み C6)。
    Normal,
    /// 小さいかな (余りの重み C4)。
    Small,
}

/// かなの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Script {
    /// ひらがな (余りの重み E4)。
    Hiragana,
    /// カタカナ (余りの重み C4)。
    Katakana,
}

include!(concat!(env!("OUT_DIR"), "/sortkey_table.rs"));
include!(concat!(env!("OUT_DIR"), "/sortkey_japanese_table.rs"));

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

/// 日本語 (日本) の地域の 2 バイトの文字 `code` (先頭のバイトが上) の重み。
///
/// # 契約
/// - 後: guest/sortkeyja.ja-golden で測った文字はその重み、他は `Unmeasured` @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: 文字のコードは u16 の全ての値をとる (表の外は測っていない)
#[flux_rs::sig(fn(u16) -> Weight)]
fn japanese_char(code: u16) -> Weight {
    JAPANESE_CHARS.binary_search_by_key(&code, |(measured, _)| *measured).ok().and_then(|at| JAPANESE_CHARS.get(at)).map_or(Weight::Unmeasured, |(_, weight)| *weight)
}

/// 列の文字ごとの重み (日本語の地域では 2 バイトの文字を一つにまとめる)。
///
/// # 契約
/// - 拒む: 測っていない文字か、後ろのバイトの無い先頭のバイトを含めば `None`
/// - 後: 文字の順の重み (`Unmeasured` を含まない) @test(sake::guests sortkey::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], CodePage) -> Option<Vec<Weight>>)]
fn weights(text: &[u8], code_page: CodePage) -> Option<Vec<Weight>> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.iter().copied();
    while let Some(byte) = bytes.next() {
        let found = match code_page {
            CodePage::Japanese if cp932::is_lead(byte) => japanese_char(u16::from_be_bytes([byte, bytes.next()?])),
            CodePage::Japanese | CodePage::Western => weight(byte, code_page),
        };
        if found == Weight::Unmeasured {
            return None;
        }
        out.push(found);
    }
    Some(out)
}

/// 大文字の印 (大文字と小文字の重み)。
const UPPER: u8 = 0x12;
/// 全角の幅の重み (大文字と小文字の重みの欄)。
const WIDE: u8 = 0x03;
/// 既定の大文字と小文字の重みと区別の重み。
const PLAIN: u8 = 0x02;
/// 濁音の区別の重み。
const VOICED: u8 = 0x05;
/// 区切り。
const SEPARATOR: u8 = 0x01;
/// 余りの重みの区切り。
const EXTRA_END: u8 = 0xFF;
/// 余りの重みの二つ目の欄の頭 (測った列ではいつも 02)。
const EXTRA_MARK: u8 = 0x02;
/// 普通の大きさのかなの余りの重み。
const NORMAL_KANA: u8 = 0xC6;
/// 小さいかなとカタカナの余りの重み。
const MARKED_KANA: u8 = 0xC4;
/// ひらがなの余りの重み。
const HIRAGANA: u8 = 0xE4;

/// 終わりの `default` を除いた重みの列。
///
/// # 契約
/// - 後: 終わりが `default` でない (空もある) 前の部分 @kani(kana_extra_shape)
///
/// 篩型で絞らない: 重みは u8 の全ての値をとる
#[flux_rs::sig(fn(Vec<u8>, u8) -> Vec<u8>)]
fn trimmed(mut weights: Vec<u8>, default: u8) -> Vec<u8> {
    while weights.last() == Some(&default) {
        weights.pop();
    }
    weights
}

/// かなの余りの重み (かなが無ければ空)。
///
/// # 契約
/// - 後: かなが無ければ空、あれば「大きさの重み (終わりの C6 を除く)、FF、02、種類の重み (終わりの E4 を除く)、FF、FF」 @kani(kana_extra_shape) @test(sake::guests sortkeyja_matches_japanese_windows)
#[flux_rs::sig(fn(&[Kana]) -> Vec<u8>)]
fn kana_extra(kanas: &[Kana]) -> Vec<u8> {
    if kanas.is_empty() {
        return Vec::new();
    }
    let sizes = kanas.iter().map(|kana| match kana.size {
        KanaSize::Normal => NORMAL_KANA,
        KanaSize::Small => MARKED_KANA,
    });
    let scripts = kanas.iter().map(|kana| match kana.script {
        Script::Hiragana => HIRAGANA,
        Script::Katakana => MARKED_KANA,
    });
    let mut extra = trimmed(sizes.collect(), NORMAL_KANA);
    extra.extend([EXTRA_END, EXTRA_MARK]);
    extra.extend(trimmed(scripts.collect(), HIRAGANA));
    extra.extend([EXTRA_END, EXTRA_END]);
    extra
}

/// バイトの列の並べ方のキー。
///
/// # 契約
/// - 拒む: 0x00、表に無い文字、0x80 以上の 1 バイトの文字、後ろのバイトの無い先頭のバイトを含めば `None`
/// - 後: 主・区別・大文字と小文字・余り・特別の重みを 01 で区切り 00 で終えたキー (`ignore_case` なら大文字の印を 02 にする) @test(sake::guests sortkey::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる (測っていない値は None)
#[flux_rs::sig(fn(&[u8], bool, CodePage) -> Option<Vec<u8>>)]
pub(super) fn sort_key(text: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Vec<u8>> {
    let mut primary = Vec::new();
    let mut marks = Vec::new();
    let mut cases = Vec::new();
    let mut kanas = Vec::new();
    let mut special = Vec::new();
    let mut counted: u16 = 0;
    for found in weights(text, code_page)? {
        let (weight, mark, case) = match found {
            Weight::Unmeasured => return None,
            Weight::Special(weight) => {
                special.extend_from_slice(&u16::MAX.saturating_sub(counted).to_be_bytes());
                special.extend_from_slice(&weight);
                continue;
            }
            Weight::Primary(weight) => (weight, PLAIN, PLAIN),
            Weight::Upper(weight) => (weight, PLAIN, if ignore_case { PLAIN } else { UPPER }),
            Weight::Wide(weight) => (weight, PLAIN, WIDE),
            Weight::Kana(kana) => {
                kanas.push(kana);
                let mark = match kana.voicing {
                    Voicing::Plain => PLAIN,
                    Voicing::Voiced => VOICED,
                };
                (kana.primary, mark, PLAIN)
            }
        };
        primary.extend_from_slice(&weight);
        marks.push(mark);
        cases.push(case);
        counted = counted.saturating_add(1);
    }
    let mut key = primary;
    key.push(SEPARATOR);
    key.extend(trimmed(marks, PLAIN));
    key.push(SEPARATOR);
    key.extend(trimmed(cases, PLAIN));
    key.push(SEPARATOR);
    key.extend(kana_extra(&kanas));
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
#[flux_rs::sig(fn(&[u8], &[u8], bool, CodePage) -> Option<Ordering>)]
pub(super) fn compare_keys(first: &[u8], second: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Ordering> {
    Some(sort_key(first, ignore_case, code_page)?.cmp(&sort_key(second, ignore_case, code_page)?))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::sort_key;
    use crate::run::CodePage;

    /// 0x5C のキー: 英語 (米国) は 07 41、日本語 (日本) は 07 9A (guest/sortkey.golden と 808 の日本語の環境の測定)。
    /// 他の文字は同じ表。
    #[test]
    fn the_japanese_yen_sorts_where_measured() {
        assert_eq!(sort_key(b"\\", false, CodePage::Western), Some(vec![0x07, 0x41, 1, 1, 1, 1, 0]));
        assert_eq!(sort_key(b"\\", false, CodePage::Japanese), Some(vec![0x07, 0x9A, 1, 1, 1, 1, 0]));
        assert_eq!(sort_key(b"aB-", false, CodePage::Japanese), sort_key(b"aB-", false, CodePage::Western));
    }
}
