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
//! - 932 の日本語 (日本) の地域の ASCII でない文字は全ての文字の主の重みも測った (sortkey/primary.rs)。キーの表に無い文字を含む
//!   列は、キーは作らず、主の重みで順の決まる比べ方だけを答える。
//!
//! 0x00、英語 (米国) の地域の 0x80 以上のバイトは測っていない (扱わない使い方として止める)。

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

/// 列の `at` から始まる文字の重みとバイトの数 (日本語の地域では 2 バイトの文字を一つにまとめる)。
///
/// # 契約
/// - 拒む: 列の終わり、測っていない文字、後ろのバイトの無い先頭のバイトは `None`
/// - 後: 文字の重み (`Unmeasured` でない) と、その文字のバイトの数 (1 か 2) @test(sake::guests sortkey::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], usize, CodePage) -> Option<(Weight, usize)>)]
fn char_weight(text: &[u8], at: usize, code_page: CodePage) -> Option<(Weight, usize)> {
    let byte = *text.get(at)?;
    let (found, len) = match code_page {
        CodePage::Japanese if cp932::is_lead(byte) => (japanese_char(u16::from_be_bytes([byte, *text.get(at.checked_add(1)?)?])), 2),
        CodePage::Japanese | CodePage::Western => (weight(byte, code_page), 1),
    };
    if found == Weight::Unmeasured { None } else { Some((found, len)) }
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

/// 文字ごとの重みの列で、終わりの既定の重みを除いたもの (既定の重みは後ろに既定でない重みが来たときだけ書く)。
#[derive(Debug)]
struct Trailing {
    /// 書いた重み (終わりは既定の重みでない)。
    bytes: Vec<u8>,
    /// まだ書いていない終わりの既定の重みの数。
    pending: usize,
    /// 既定の重み。
    default: u8,
}

impl Trailing {
    /// 空の列。
    ///
    /// # 契約
    /// - 後: 書いた重みも書いていない重みも無い @kani(trailing_weights_trim)
    ///
    /// 篩型で絞らない: 既定の重みは u8 の全ての値をとる
    #[flux_rs::spec(fn(u8) -> Self)]
    const fn new(default: u8) -> Self {
        Self { bytes: Vec::new(), pending: 0, default }
    }

    /// 重みを一つ足す。
    ///
    /// # 契約
    /// - 後: 既定の重みなら書かずに数え、他はそれまでの既定の重みを書いてから書く @kani(trailing_weights_trim)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 重みは u8 の全ての値をとる
    #[flux_rs::spec(fn(&mut Self, u8))]
    fn push(&mut self, weight: u8) {
        if weight == self.default {
            self.pending = self.pending.saturating_add(1);
        } else {
            self.bytes.resize(self.bytes.len().saturating_add(self.pending), self.default);
            self.pending = 0;
            self.bytes.push(weight);
        }
    }
}

/// かなの大きさの余りの重み。
///
/// # 契約
/// - 後: 小さいかなは C4、他は C6 @kani(kana_extra_shape)
#[flux_rs::sig(fn(KanaSize) -> u8{v: v == 0xC4 || v == 0xC6})]
const fn size_weight(size: KanaSize) -> u8 {
    match size {
        KanaSize::Normal => NORMAL_KANA,
        KanaSize::Small => MARKED_KANA,
    }
}

/// かなの種類の余りの重み。
///
/// # 契約
/// - 後: カタカナは C4、ひらがなは E4 @kani(kana_extra_shape)
#[flux_rs::sig(fn(Script) -> u8{v: v == 0xC4 || v == 0xE4})]
const fn script_weight(script: Script) -> u8 {
    match script {
        Script::Hiragana => HIRAGANA,
        Script::Katakana => MARKED_KANA,
    }
}

/// かなごとの大きさの重み `sizes` と種類の重み `scripts` (かなの順、終わりの既定の重みを除いたもの) からの余りの重み。
///
/// # 契約
/// - 後: かなが無ければ (`sizes` に何も足していなければ) 空、あれば「大きさの重み、FF、02、種類の重み、FF、FF」 @kani(kana_extra_shape) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: 重みは u8 の全ての値をとる
#[flux_rs::spec(fn(Trailing, Trailing) -> Vec<u8>)]
fn kana_extra(sizes: Trailing, scripts: Trailing) -> Vec<u8> {
    if sizes.bytes.is_empty() && sizes.pending == 0 {
        return Vec::new();
    }
    let mut extra = sizes.bytes;
    extra.extend([EXTRA_END, EXTRA_MARK]);
    extra.extend(scripts.bytes);
    extra.extend([EXTRA_END, EXTRA_END]);
    extra
}

/// 一文字がキーの欄に足すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// 測っていない文字。
    Unmeasured,
    /// 特別の重みだけ (主の重みを持たない)。
    Special([u8; 2]),
    /// 主の重みを持つ文字: 主の重み、区別の重み、大文字と小文字の重み、かなならその大きさと種類の余りの重み。
    Counted {
        /// 主の重み。
        primary: [u8; 2],
        /// 区別の重み。
        mark: u8,
        /// 大文字と小文字の重み。
        case: u8,
        /// かなの大きさと種類の余りの重み。
        kana: Option<(u8, u8)>,
    },
}

/// 一文字の重み `weight` がキーの欄に足すもの。
///
/// # 契約
/// - 後: 主の重みを持つ文字は区別の重み (濁音 05、他 02)、大文字と小文字の重み (大文字 12 で `ignore_case` なら 02、全角 03、他 02)、かなの余りの重み。特別の重みはそのまま @kani(sort_key_shape_and_case)
fn part(weight: Weight, ignore_case: bool) -> Part {
    let counted = |primary, mark, case| Part::Counted { primary, mark, case, kana: None };
    match weight {
        Weight::Unmeasured => Part::Unmeasured,
        Weight::Special(weight) => Part::Special(weight),
        Weight::Primary(primary) => counted(primary, PLAIN, PLAIN),
        Weight::Upper(primary) => counted(primary, PLAIN, if ignore_case { PLAIN } else { UPPER }),
        Weight::Wide(primary) => counted(primary, PLAIN, WIDE),
        Weight::Kana(kana) => {
            let mark = match kana.voicing {
                Voicing::Plain => PLAIN,
                Voicing::Voiced => VOICED,
            };
            Part::Counted { primary: kana.primary, mark, case: PLAIN, kana: Some((size_weight(kana.size), script_weight(kana.script))) }
        }
    }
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
        // 幅の重みとかなの重みは 2 バイトの文字だけが持つ (一バイトの表には無い)。持てば一般の手順で作る。
        Weight::Wide(_) | Weight::Kana(_) => sort_key_general(&[byte], ignore_case, code_page),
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
    let mut marks = Trailing::new(PLAIN);
    let mut cases = Trailing::new(PLAIN);
    let mut sizes = Trailing::new(NORMAL_KANA);
    let mut scripts = Trailing::new(HIRAGANA);
    let mut special = Vec::new();
    let mut counted: u16 = 0;
    let mut at = 0;
    while at < text.len() {
        let (found, len) = char_weight(text, at, code_page)?;
        at = at.saturating_add(len);
        let (weight, mark, case) = match part(found, ignore_case) {
            Part::Unmeasured => return None,
            Part::Special(weight) => {
                special.extend_from_slice(&u16::MAX.saturating_sub(counted).to_be_bytes());
                special.extend_from_slice(&weight);
                continue;
            }
            Part::Counted { primary, mark, case, kana } => {
                if let Some((size, script)) = kana {
                    sizes.push(size);
                    scripts.push(script);
                }
                (primary, mark, case)
            }
        };
        primary.extend_from_slice(&weight);
        marks.push(mark);
        cases.push(case);
        counted = counted.saturating_add(1);
    }
    let mut key = primary;
    key.push(SEPARATOR);
    key.extend(marks.bytes);
    key.push(SEPARATOR);
    key.extend(cases.bytes);
    key.push(SEPARATOR);
    key.extend(kana_extra(sizes, scripts));
    key.push(SEPARATOR);
    key.extend_from_slice(&special);
    key.push(0);
    Some(key)
}

/// 大文字と小文字を区別しない並びの順 (lstrcmpiA と、user32 の一覧の CBS_SORT)。
///
/// # 契約
/// - 拒む: 並びの順を測っていないバイトがあれば `None`
/// - 後: 同じバイトなら等しい、他は [`compare_keys`] の順 @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u8], &[u8], CodePage) -> Option<Ordering>)]
pub(in crate::win) fn text_order(first: &[u8], second: &[u8], code_page: CodePage) -> Option<Ordering> {
    if first == second { Some(Ordering::Equal) } else { compare_keys(first, second, true, code_page) }
}

/// 二つの列をキーの順に比べる。
///
/// # 契約
/// - 拒む: 0x00 を含むか、英語 (米国) の地域で ASCII でないバイトを含むか、932 の日本語 (日本) の地域でキーの表に無い文字を含み主の重みで順が決まらなければ `None`
/// - 後: 両方のキーを作れればキーのバイトの列の辞書順 (ASCII と guest/sortkeyja.ja-golden の文字)、他は主の重みの列の順 ([`primary::order`]) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows) @test(the_measured_pairs_order_like_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8], &[u8], bool, CodePage) -> Option<Ordering>)]
pub(super) fn compare_keys(first: &[u8], second: &[u8], ignore_case: bool, code_page: CodePage) -> Option<Ordering> {
    if let Some(order) = compare_full_keys(first, second, ignore_case, code_page) {
        return Some(order);
    }
    match code_page {
        CodePage::Western => None,
        CodePage::Japanese => {
            let (a, b) = (primary::primaries(first)?, primary::primaries(second)?);
            primary::order(&a.known, a.cut, &b.known, b.cut)
        }
    }
}

/// 二つの列を完全なキー (`sort_key`) のバイトの辞書順に比べる (ASCII と guest/sortkeyja.ja-golden の文字の列の順)。
///
/// # 契約
/// - 拒む: どちらかのキーが作れなければ (0x00、英語 (米国) の地域の ASCII でないバイト、日本語の地域のキーの表に無い文字) `None`
/// - 後: 二つのキーのバイトの列の辞書順 @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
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
