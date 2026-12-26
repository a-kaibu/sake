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
//! - SORT_STRINGSORT (guest/stringsort.ja-golden) では、特別の重み (w, 12) の文字 (ASCII のハイフン・アポストロフィ・制御文字) が
//!   主の重み (06, w) を持ち、特別の重みの欄は空になる。他の文字の重みは変わらない。比べるときは、片方の主の重みが先に
//!   終わり、もう片方の残りがこの (06, w) だけなら、残りより先に後の欄 (区別・大文字と小文字・余り) の違いで決まる
//!   (guest/stringtail.ja-golden。"A" は "a-" より後、"a" は "A-" より前)。
//!
//! - 932 の一つだけのバイト 0x80 から 0xFF の列 (guest/lonebyte.ja-golden): キーは測った表の通り。後ろのバイトの無い先頭の
//!   バイトは UTF-16 の U+30FB になり、主の重み 0A 0E と幅の重み 03 で並ぶ (列の終わりでも同じ)。
//!
//! 0x00、英語 (米国) の地域の 0x80 以上のバイトは測っていない (扱わない使い方として止める)。

use std::cmp::Ordering;

use sake_num::{Absent, OrAbsent as _};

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
include!(concat!(env!("OUT_DIR"), "/sortkey_lone_table.rs"));

/// 列の終わりの、後ろのバイトの無い先頭のバイトの主の重み (U+30FB、guest/lonebyte.ja-golden の pair の行)。幅の重み 03 も持つ。
const LONE_LEAD: [u8; 2] = [0x0A, 0x0E];

/// guest/lonebyte.ja-golden の順から決まる 2 バイトの文字の重み (コードの順): 全角の中点 (どの旗でも後ろの無い先頭のバイトと等しい、
/// 0x81 の行)、あ・ア・ン (主の重みは半角のｱ・ﾝと等しく、かなの種類の重みだけが違う、0xB1 と 0xDD の行)。
const ORDERED_CHARS: [(u16, Weight); 4] = [
    (0x8145, Weight::Wide(LONE_LEAD)),
    (0x82A0, full_kana([0x22, 0x02], Script::Hiragana)),
    (0x8341, full_kana([0x22, 0x02], Script::Katakana)),
    (0x8393, full_kana([0x22, 0x80], Script::Katakana)),
];

/// 普通の大きさの清音のかなの重み。
///
/// # 契約
/// - 後: 主の重み `primary` と種類 `script` の、濁点の無い普通の大きさのかな @test(sake::guests lonebyte_matches_japanese_windows)
///
/// 篩型で絞らない: 重みは u8 の全ての値をとる
const fn full_kana(primary: [u8; 2], script: Script) -> Weight {
    Weight::Kana(Kana { primary, voicing: Voicing::Plain, size: KanaSize::Normal, script })
}

/// 日本語 (日本) の地域で英語 (米国) と違う重み (808 の日本語の環境の sortkey の測定)。
const JAPANESE_WEIGHTS: [(u8, Weight); 1] = [(b'\\', Weight::Primary([0x07, 0x9A]))];

/// NORM_IGNORECASE。
const NORM_IGNORECASE: u32 = 0x1;
/// SORT_STRINGSORT。
const SORT_STRINGSORT: u32 = 0x1000;
/// NORM_IGNORESYMBOLS。
const NORM_IGNORESYMBOLS: u32 = 0x4;
/// SORT_DIGITSASNUMBERS。
const SORT_DIGITSASNUMBERS: u32 = 0x8;
/// LINGUISTIC_IGNORECASE。
const LINGUISTIC_IGNORECASE: u32 = 0x10;
/// NORM_IGNORENONSPACE と LINGUISTIC_IGNOREDIACRITIC。
const IGNORE_MARKS: u32 = 0x22;
/// UTF-16 の列を比べる関数の受け取る全ての旗。上の旗の他は、NORM_IGNOREKANATYPE・NORM_IGNOREWIDTH (0x30000) と、0x08000000・0x10000000・0x40000000。
const LINGUISTIC: u32 = NORM_IGNORECASE | SORT_STRINGSORT | NORM_IGNORESYMBOLS | SORT_DIGITSASNUMBERS | LINGUISTIC_IGNORECASE | IGNORE_MARKS | 0x5803_0000;
/// ASCII でない文字の順も変えないことを測った旗。
pub(super) const PLAIN_FLAGS: u32 = NORM_IGNORECASE | SORT_STRINGSORT | LINGUISTIC_IGNORECASE;
/// ASCII の特別の重みの下のバイト。
const SPECIAL_KIND: u8 = 0x12;
/// SORT_STRINGSORT での特別の重みの文字の主の重みの上のバイト。
const SYMBOL: u8 = 0x06;

/// 並べ方の決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rules {
    /// 大文字と小文字を区別しない (NORM_IGNORECASE)。
    pub(super) ignore_case: bool,
    /// ハイフン・アポストロフィ・制御文字を他の記号と同じに並べる (SORT_STRINGSORT)。
    pub(super) string_sort: bool,
    /// 数字の並びを数の順に並べる (SORT_DIGITSASNUMBERS)。
    pub(super) numbers: bool,
    /// ASCII の英数字でない文字を無いものとする (NORM_IGNORESYMBOLS)。
    pub(super) ignore_symbols: bool,
    /// 地域 (コードページの設定)。
    pub(super) code_page: CodePage,
}

impl Rules {
    /// 比べ方の旗 `flags` の決まり。
    ///
    /// # 契約
    /// - 拒む: NORM_IGNORECASE と SORT_STRINGSORT の他の旗は `None`
    /// - 後: 旗ごとの決まり @kani(sort_rules_of_flags)
    ///
    /// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
    pub(super) const fn of(flags: u32, code_page: CodePage) -> Option<Self> {
        if flags & !(NORM_IGNORECASE | SORT_STRINGSORT) != 0 {
            return None;
        }
        Some(Self { ignore_case: flags & NORM_IGNORECASE != 0, string_sort: flags & SORT_STRINGSORT != 0, numbers: false, ignore_symbols: false, code_page })
    }

    /// UTF-16 の列を比べる旗 `flags` の決まり (guest/varcmpkind.golden・guest/varcmpedge.golden)。
    ///
    /// # 契約
    /// - 拒む: 決まっていない旗と、NORM_IGNORECASE と LINGUISTIC_IGNORECASE の組、NORM_IGNORENONSPACE と LINGUISTIC_IGNOREDIACRITIC の組は `None` (ERROR_INVALID_FLAGS)
    /// - 後: 旗ごとの決まり。ASCII の文字の順を変えない旗は決まりにならない @kani(linguistic_rules_of_flags)
    ///
    /// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
    pub(super) fn linguistic(flags: u32, code_page: CodePage) -> Option<Self> {
        let both = |pair: u32| flags & pair == pair;
        if flags & !LINGUISTIC != 0 || both(NORM_IGNORECASE | LINGUISTIC_IGNORECASE) || both(IGNORE_MARKS) {
            return None;
        }
        Some(Self {
            ignore_case: flags & (NORM_IGNORECASE | LINGUISTIC_IGNORECASE) != 0,
            string_sort: flags & SORT_STRINGSORT != 0,
            numbers: flags & SORT_DIGITSASNUMBERS != 0,
            ignore_symbols: flags & NORM_IGNORESYMBOLS != 0,
            code_page,
        })
    }

    /// 1 バイトの文字の重みを、この決まりで並べる重みにする。
    ///
    /// # 契約
    /// - 後: SORT_STRINGSORT なら特別の重み (w, 12) は主の重み (06, w)、他の重みはそのまま。12 でない特別の重みは測っていない @kani(string_sort_weights) @test(sake::guests stringsort_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 重みはどの値でも (移すだけ)
    const fn placed(self, weight: Weight) -> Weight {
        match weight {
            Weight::Special([value, SPECIAL_KIND]) if self.string_sort => Weight::Primary([SYMBOL, value]),
            Weight::Special(_) if self.string_sort => Weight::Unmeasured,
            Weight::Unmeasured | Weight::Primary(_) | Weight::Upper(_) | Weight::Special(_) | Weight::Wide(_) | Weight::Kana(_) => weight,
        }
    }
}

/// 地域 (コードページの設定) での一文字の重み。
///
/// # 契約
/// - 後: 932 の設定で日本語の表にある文字はその重み、他は英語 (米国) の表の重み (表の外は測っていない) を、[`Rules::placed`] で移したもの @test(sake::guests sortkey::the_default_host_matches_windows) @test(the_japanese_yen_sorts_where_measured)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる (表の外は測っていない)
fn weight(byte: u8, rules: Rules) -> Weight {
    let japanese = match rules.code_page {
        CodePage::Japanese => JAPANESE_WEIGHTS.iter().find(|(measured, _)| *measured == byte).map(|(_, weight)| *weight),
        CodePage::Western => None,
    };
    rules.placed(japanese.absent_with(Absent::Omitted, || SORT_WEIGHTS.get(usize::from(byte)).copied().absent(Absent::PastEnd, Weight::Unmeasured)))
}

/// 日本語 (日本) の地域の 2 バイトの文字 `code` (先頭のバイトが上) の重み。
///
/// # 契約
/// - 後: guest/sortkeyja.ja-golden で測った文字と [`ORDERED_CHARS`] の文字はその重み、他は `Unmeasured` @test(sake::guests lonebyte_matches_japanese_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: 文字のコードは u16 の全ての値をとる (表の外は測っていない)
fn japanese_char(code: u16) -> Weight {
    if let Some((_, weight)) = ORDERED_CHARS.iter().find(|(ordered, _)| *ordered == code) {
        return *weight;
    }
    JAPANESE_CHARS.binary_search_by_key(&code, |(measured, _)| *measured).ok().and_then(|at| JAPANESE_CHARS.get(at)).map(|(_, weight)| *weight).absent(Absent::PastEnd, Weight::Unmeasured)
}

/// 列の `at` から始まる文字の重みとバイトの数 (日本語の地域では 2 バイトの文字を一つにまとめる)。
///
/// # 契約
/// - 拒む: 列の終わり、測っていない文字は `None`
/// - 後: 文字の重み (`Unmeasured` でない) と、その文字のバイトの数 (1 か 2)。列の終わりの先頭のバイトは [`LONE_LEAD`] @test(sake::guests lonebyte_matches_japanese_windows) @test(sake::guests sortkey::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
fn char_weight(text: &[u8], at: usize, rules: Rules) -> Option<(Weight, usize)> {
    let byte = *text.get(at)?;
    let (found, len) = match rules.code_page {
        CodePage::Japanese if cp932::is_lead(byte) => text.get(at.checked_add(1)?).map(|trail| (japanese_char(u16::from_be_bytes([byte, *trail])), 2)).absent(Absent::PastEnd, (Weight::Wide(LONE_LEAD), 1)),
        CodePage::Japanese | CodePage::Western => (weight(byte, rules), 1),
    };
    if found == Weight::Unmeasured { None } else { Some((found, len)) }
}

/// 一つの数として読む数字の数の上限。長い並びは、前から区切って読む。
const RUN: usize = 19;
/// 数字の 0 の主の重み。
const ZERO: [u8; 2] = [0x0C, 0x03];
/// 数の重みのバイトに立てて、区切りと記号の重みと重ならないようにするビット。
const HIGH: u8 = 0x80;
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
/// - 拒む: 0x00、表に無い文字、二文字以上の列の中の 0x80 以上の 1 バイトの文字を含めば `None`
/// - 後: 主・区別・大文字と小文字・余り・特別の重みを 01 で区切り 00 で終えたキー (NORM_IGNORECASE なら大文字の印を 02 に、SORT_STRINGSORT なら特別の重みを主の重みにする) @test(sake::guests sortkey::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる (測っていない値は None)
pub(super) fn sort_key(text: &[u8], rules: Rules) -> Option<Vec<u8>> {
    if let [byte] = text && !rules.numbers && !rules.ignore_symbols {
        return single_byte_key(*byte, rules);
    }
    sort_key_general(text, rules)
}

/// 一バイトのキーは途中のバッファを作らず、一度だけ確保する。
/// # 契約
/// - 拒む: 重みが未測定なら None
/// - 後: 主・大文字小文字・特別の重みを所定の順で組み立てて 00 で終える。932 の設定の 0x80 以上は測ったキー (どの決まりでも同じ) @test(sake::guests lonebyte_matches_japanese_windows)
///
/// 篩型で絞らない: 全ての u8 が入力になり、未測定の値は None で返す
fn single_byte_key(byte: u8, rules: Rules) -> Option<Vec<u8>> {
    const S: u8 = SEPARATOR;
    if let (CodePage::Japanese, Some(at)) = (rules.code_page, byte.checked_sub(0x80)) {
        return LONE_KEYS.get(usize::from(at)).map(|key| key.to_vec());
    }
    match weight(byte, rules) {
        Weight::Unmeasured => None,
        Weight::Primary([a, b]) => Some(vec![a, b, S, S, S, S, 0]),
        Weight::Upper([a, b]) => Some(if rules.ignore_case { vec![a, b, S, S, S, S, 0] } else { vec![a, b, S, S, UPPER, S, S, 0] }),
        Weight::Special([a, b]) => Some(vec![S, S, S, S, 0xFF, 0xFF, a, b, 0]),
        // 幅の重みとかなの重みは 2 バイトの文字だけが持つ (一バイトの表には無い)。持てば一般の手順で作る。
        Weight::Wide(_) | Weight::Kana(_) => sort_key_general(&[byte], rules),
    }
}

/// `text` の始めの 19 字までの数字の並びの、数の順に並ぶ主の重みと、読んだ長さ (SORT_DIGITSASNUMBERS、guest/varcmpedge.golden の c の行と guest/varcmprun.golden の l の行)。
///
/// # 契約
/// - 拒む: 数字で始まらなければ `None`
/// - 後: 重みは、数の小さい順、同じ数なら前の 0 の多い順に並ぶ。長さは偶数で、始めの 2 バイトは数字 0 の主の重み、他は 0x80 以上 @test(prop::digit_runs_order)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
fn number(text: &[u8]) -> Option<(Vec<u8>, usize)> {
    let len = text.iter().take(RUN).take_while(|byte| byte.is_ascii_digit()).count();
    let run = text.get(..len).filter(|run| !run.is_empty())?;
    let zeros = run.iter().take_while(|byte| **byte == b'0').count();
    let digits = run.get(zeros..).absent_default(Absent::PastEnd);
    let mut weight = ZERO.to_vec();
    weight.extend(ascending(digits.len()));
    weight.extend(digits.iter().map(|digit| digit | HIGH));
    if !digits.len().is_multiple_of(2) {
        weight.push(HIGH);
    }
    weight.extend(ascending(zeros).map(|byte| !byte | HIGH));
    Some((weight, len))
}

/// 数 `count` の、7 ビットずつの 6 バイト。
///
/// # 契約
/// - 後: どのバイトも 0x80 以上で、バイトの列の順は数の順 @kani(digit_counts_order)
///
/// 篩型で絞らない: 数はゲストの文字列の長さ (2 の 32 乗より小さい)
fn ascending(count: usize) -> [u8; 6] {
    let count = sake_num::len64(count);
    [35, 28, 21, 14, 7, 0].map(|shift| {
        let [low, ..] = (count >> shift).to_le_bytes();
        low | HIGH
    })
}

/// 任意の長さのバイト列から従来の手順でキーを作る。
fn sort_key_general(text: &[u8], rules: Rules) -> Option<Vec<u8>> {
    let mut primary = Vec::new();
    let mut marks = Trailing::new(PLAIN);
    let mut cases = Trailing::new(PLAIN);
    let mut sizes = Trailing::new(NORMAL_KANA);
    let mut scripts = Trailing::new(HIRAGANA);
    let mut special = Vec::new();
    let mut counted: u16 = 0;
    let mut at = 0;
    while at < text.len() {
        let rest = text.get(at..).absent_default(Absent::PastEnd);
        if rules.ignore_symbols && rest.first().is_some_and(|byte| byte.is_ascii() && !byte.is_ascii_alphanumeric()) {
            at = at.saturating_add(1);
            continue;
        }
        if rules.numbers && let Some((weight, len)) = number(rest) {
            at = at.saturating_add(len);
            primary.extend(weight);
            marks.push(PLAIN);
            cases.push(PLAIN);
            counted = counted.saturating_add(1);
            continue;
        }
        let (found, len) = char_weight(text, at, rules)?;
        at = at.saturating_add(len);
        let (weight, mark, case) = match part(found, rules.ignore_case) {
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
#[must_use]
pub fn text_order(first: &[u8], second: &[u8], code_page: CodePage) -> Option<Ordering> {
    if first == second { Some(Ordering::Equal) } else { compare_keys(first, second, Rules { ignore_case: true, string_sort: false, numbers: false, ignore_symbols: false, code_page }) }
}

/// 二つの列をキーの順に比べる。
///
/// # 契約
/// - 拒む: 0x00 を含むか、英語 (米国) の地域で ASCII でないバイトを含むか、932 の日本語 (日本) の地域でキーの表に無い文字を含み主の重みで順が決まらない (SORT_STRINGSORT で片方の残りが記号だけの組も) なら `None`
/// - 後: 両方のキーを作れれば [`compare_full_keys`] の順 (ASCII と guest/sortkeyja.ja-golden の文字)、他は主の重みの列の順 ([`primary::order`]) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows) @test(the_measured_pairs_order_like_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
pub(super) fn compare_keys(first: &[u8], second: &[u8], rules: Rules) -> Option<Ordering> {
    if let Some(order) = compare_full_keys(first, second, rules) {
        return Some(order);
    }
    if rules.numbers || rules.ignore_symbols {
        return None;
    }
    match rules.code_page {
        CodePage::Western => None,
        CodePage::Japanese => {
            let (a, b) = (primary::primaries(first, rules)?, primary::primaries(second, rules)?);
            if rules.string_sort && a.known.strip_prefix(b.known.as_slice()).or_else(|| b.known.strip_prefix(a.known.as_slice())).is_some_and(only_symbols) {
                return None;
            }
            primary::order(&a.known, a.cut, &b.known, b.cut)
        }
    }
}

/// 二つの列を完全なキー (`sort_key`) の順に比べる (ASCII と guest/sortkeyja.ja-golden の文字の列の順)。
///
/// # 契約
/// - 拒む: どちらかのキーが作れなければ (0x00、英語 (米国) の地域の ASCII でないバイト、日本語の地域のキーの表に無い文字) `None`
/// - 後: 二つのキーのバイトの列の辞書順、SORT_STRINGSORT なら [`string_sort_order`] の順 @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests sortkeyja_matches_japanese_windows)
///
/// 篩型で絞らない: バイトは文字の値で、u8 の全ての値をとる
fn compare_full_keys(first: &[u8], second: &[u8], rules: Rules) -> Option<Ordering> {
    let (first, second) = (sort_key(first, rules)?, sort_key(second, rules)?);
    Some(if rules.string_sort { string_sort_order(&first, &second) } else { first.cmp(&second) })
}

/// 主の重みの残り `rest` が、SORT_STRINGSORT で主の重みを持った特別の重みの文字だけか。
///
/// # 契約
/// - 後: 2 バイトごとの上のバイトが全て 06 なら真 (空も真) @kani(string_sort_tails)
///
/// 篩型で絞らない: 重みは u8 の全ての値をとる
fn only_symbols(rest: &[u8]) -> bool {
    rest.iter().step_by(2).all(|high| *high == SYMBOL)
}

/// キー `key` の、主の重みと、その区切りからの残り。
///
/// # 契約
/// - 拒む: なし
/// - 後: 最初の [`SEPARATOR`] の前と後 (区切りは後に入る)。区切りが無ければ全てが主の重み @kani(string_sort_tails)
///
/// 篩型で絞らない: キーはバイトの列で、どの長さでも
fn primary_part(key: &[u8]) -> (&[u8], &[u8]) {
    key.iter().position(|byte| *byte == SEPARATOR).and_then(|at| key.split_at_checked(at)).absent(Absent::NotFound, (key, &[]))
}

/// SORT_STRINGSORT の二つのキーの順。
///
/// # 契約
/// - 前: `first` と `second` は SORT_STRINGSORT の決まりの [`sort_key`] のキー @caller
/// - 後: 片方の主の重みがもう片方の先頭と同じで、残りが [`only_symbols`] なら、主の重みより後の欄の順、それも同じなら主の重みの短い方が先。他はキーのバイトの列の辞書順 @kani(string_sort_tails) @test(sake::guests stringtail_matches_japanese_windows) @test(sake::guests stringsort_matches_japanese_windows)
///
/// 篩型で絞らない: キーはバイトの列で、どの長さでも
fn string_sort_order(first: &[u8], second: &[u8]) -> Ordering {
    let ((a, a_rest), (b, b_rest)) = (primary_part(first), primary_part(second));
    match a.strip_prefix(b).or_else(|| b.strip_prefix(a)) {
        Some(tail) if only_symbols(tail) => a_rest.cmp(b_rest).then(a.len().cmp(&b.len())),
        Some(_) | None => first.cmp(second),
    }
}

mod primary;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{Rules, sort_key, sort_key_general};
    use crate::run::CodePage;

    /// 一バイトのキーは一般の手順と同じ。932 の 0x80 以上の一バイトは一般の手順の扱わない、測ったキー ([`super::single_byte_key`])。
    #[test]
    fn single_byte_keys_match_the_general_encoder() {
        for (code_page, last) in [(CodePage::Western, u8::MAX), (CodePage::Japanese, 0x7F)] {
            for (ignore_case, string_sort) in [(false, false), (false, true), (true, false), (true, true)] {
                let rules = Rules { ignore_case, string_sort, numbers: false, ignore_symbols: false, code_page };
                for byte in 0..=last {
                    assert_eq!(sort_key(&[byte], rules), sort_key_general(&[byte], rules));
                }
            }
        }
    }

    /// 0x5C のキー: 英語 (米国) は 07 41、日本語 (日本) は 07 9A (guest/sortkey.golden と 808 の日本語の環境の測定)。
    /// 他の文字は同じ表。
    #[test]
    fn the_japanese_yen_sorts_where_measured() {
        let key = |text: &[u8], code_page| sort_key(text, Rules { ignore_case: false, string_sort: false, numbers: false, ignore_symbols: false, code_page });
        assert_eq!(key(b"\\", CodePage::Western), Some(vec![0x07, 0x41, 1, 1, 1, 1, 0]));
        assert_eq!(key(b"\\", CodePage::Japanese), Some(vec![0x07, 0x9A, 1, 1, 1, 1, 0]));
        assert_eq!(key(b"aB-", CodePage::Japanese), key(b"aB-", CodePage::Western));
    }
}

#[cfg(test)]
mod prop {
    use super::{RUN, number};
    use proptest::prelude::*;

    proptest! {
        /// 19 字までの数字の並びの重みは、数の順、同じ数なら長い方が前に並ぶ。長さは偶数で、区切りの 01 を含まない。
        #[test]
        fn digit_runs_order(first in "0{0,4}[0-9]{1,15}", second in "0{0,4}[0-9]{1,15}") {
            let (one, one_len) = number(first.as_bytes()).unwrap_or_default();
            let (other, other_len) = number(second.as_bytes()).unwrap_or_default();
            prop_assert_eq!((one_len, other_len), (first.len().min(RUN), second.len().min(RUN)));
            prop_assert!(one.len() % 2 == 0 && !one.contains(&1));
            let value = |text: &str| text.parse::<u128>().unwrap_or_default();
            let expected = value(&first).cmp(&value(&second)).then(second.len().cmp(&first.len()));
            prop_assert_eq!(one.cmp(&other), expected);
        }
    }
}
