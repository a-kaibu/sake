//! 地域の名前の規則。
//!
//! 二つの規則がある。形式と、文脈か伝統の数字の置き換えは、区切りの並びだけを見る ([`tagged`])。数字の置き換えは Windows の NLS にも
//! 名前を尋ねる ([`Names::find`])。NLS は形の合う名前を受け、受けた名前を `-` と `_` を区別せずに覚えるので、前に受けた名前なら、
//! 形の合わない `_` の区切りでも受ける。Windows 実機の約二万の名前で確かめた (guest/dwlocale.golden)。

use std::collections::BTreeSet;

/// NLS の名前の長さの上限 (LOCALE_NAME_MAX_LENGTH から終わりの 0 を除いた数)。
const LONGEST: usize = 84;
/// `-`。
const HYPHEN: u16 = 0x2D;
/// `_`。
const UNDERSCORE: u16 = 0x5F;

/// 伝統の数字を DirectWrite 自身が知る言語。文脈か伝統の置き換えは、これらの言語の名前を NLS に尋ねない。
const NATIVE: [&str; 29] = [
    "ar", "as", "bn", "bo", "en", "fa", "gu", "hi", "hi-latn", "km", "kn", "kok", "lo", "ml", "mn-mong", "mr", "ne", "or", "pa", "pa-arab", "pa-guru", "ps", "sa", "syr", "ta", "te", "th", "ug", "ur",
];

/// NLS の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// 名前そのもの。
    Exact,
    /// 後ろの部分を除いた名前 (最後のエラーは ERROR_INVALID_PARAMETER になる)。
    Shortened,
    /// 無い (最後のエラーは ERROR_INVALID_PARAMETER になる)。
    Unknown,
}

/// ASCII の英字を小文字にする。
///
/// # 契約
/// - 後: A から Z は a から z、他はそのまま @kani(dwrite_locale_units)
///
/// 篩型で絞らない: 単位はどの値でも
#[flux_rs::spec(fn(u16) -> u16)]
pub(super) const fn lower(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A => unit.wrapping_add(0x20),
        _ => unit,
    }
}

/// NLS が覚える名前の単位: 小文字にし、`_` は `-` と同じにする。
///
/// # 契約
/// - 後: `_` は `-`、他は [`lower`] @kani(dwrite_locale_units)
///
/// 篩型で絞らない: 単位はどの値でも
#[flux_rs::spec(fn(u16) -> u16)]
pub(super) const fn folded(unit: u16) -> u16 {
    if unit == UNDERSCORE { HYPHEN } else { lower(unit) }
}

/// 区切りの間の一つの部分の数え方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Part {
    /// 英字の数。
    pub(super) letters: usize,
    /// 数字の数。
    pub(super) digits: usize,
    /// 他の単位を含むか。
    pub(super) other: bool,
}

impl Part {
    /// 単位を一つ数える。
    ///
    /// # 契約
    /// - 後: 英字か数字を一つ増やすか、他の単位を含む印を立てた数え方 @kani(dwrite_locale_units)
    ///
    /// 篩型で絞らない: 単位はどの値でも
    #[flux_rs::spec(fn(Self, u16) -> Self)]
    pub(super) const fn with(self, unit: u16) -> Part {
        match lower(unit) {
            0x61..=0x7A => Part { letters: self.letters.saturating_add(1), ..self },
            0x30..=0x39 => Part { digits: self.digits.saturating_add(1), ..self },
            _ => Part { other: true, ..self },
        }
    }

    /// 英字だけの `count` 文字か。
    ///
    /// # 契約
    /// - 後: 英字が `count` で、他に何も無ければ真 @kani(dwrite_locale_units)
    ///
    /// 篩型で絞らない: 数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, usize) -> bool)]
    pub(super) const fn only_letters(self, count: usize) -> bool {
        self.letters == count && self.digits == 0 && !self.other
    }

    /// 英字か数字の 1 から 8 文字か。
    ///
    /// # 契約
    /// - 後: 英字と数字が合わせて 1 から 8 で、他の単位が無ければ真 @kani(dwrite_locale_units)
    pub(super) const fn plain(self) -> bool {
        let count = self.letters.saturating_add(self.digits);
        !self.other && count >= 1 && count <= 8
    }

    /// 国の部分 (英字 2 文字か数字 3 文字) か。
    ///
    /// # 契約
    /// - 後: 英字だけの 2 文字か、数字だけの 3 文字なら真 @kani(dwrite_locale_units)
    pub(super) const fn region(self) -> bool {
        self.only_letters(2) || (self.digits == 3 && self.letters == 0 && !self.other)
    }
}

/// NLS の名前の、読み終えた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    /// まだ何も読んでいない。
    Start,
    /// 言語 (英字 2 か 3 文字)。
    Language,
    /// 文字の種類 (英字 4 文字)。
    Script,
    /// 一文字の部分の後: 続きが要る。
    Single,
    /// 国か、続きの部分の後。
    Tail,
}

impl Stage {
    /// 区切り `joint` (最初の部分は `None`) の後の部分 `part` を読んだ所。
    ///
    /// # 契約
    /// - 拒む: そこに置けない部分か区切りなら `None`
    /// - 後: 最初は一文字か言語。言語の後は `-` に続く文字の種類・国・一文字、文字の種類の後は `-` に続く国・一文字、一文字と国の後はどちらの区切りでも 1 から 8 文字 @kani(dwrite_locale_stages) @test(sake::guests dwlocale::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 区切りの単位はどの値でも
    #[flux_rs::spec(fn(Self, Option<u16>, Part) -> Option<Self>)]
    pub(super) const fn after(self, joint: Option<u16>, part: Part) -> Option<Stage> {
        let hyphen = matches!(joint, Some(HYPHEN));
        match self {
            Stage::Start if part.only_letters(1) => Some(Stage::Single),
            Stage::Start if part.only_letters(2) || part.only_letters(3) => Some(Stage::Language),
            Stage::Language if hyphen && part.only_letters(4) => Some(Stage::Script),
            Stage::Language | Stage::Script if hyphen && part.region() => Some(Stage::Tail),
            Stage::Language | Stage::Script if hyphen && part.only_letters(1) => Some(Stage::Single),
            Stage::Single | Stage::Tail if part.plain() => Some(Stage::Tail),
            Stage::Start | Stage::Language | Stage::Script | Stage::Single | Stage::Tail => None,
        }
    }
}

/// 形の合う名前か (NLS が初めて見る名前)。空の名前は不変の地域。
///
/// # 契約
/// - 後: 空か、84 単位までで [`Stage::after`] を辿って一文字の部分の直後でない所で終わるなら真 @kani(dwrite_locale_shapes) @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (段を辿るだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn shaped(name: &[u16]) -> bool {
    if name.is_empty() {
        return true;
    }
    if name.len() > LONGEST {
        return false;
    }
    let mut stage = Stage::Start;
    let mut joint = None;
    let mut part = Part::default();
    for &unit in name {
        if unit != HYPHEN && unit != UNDERSCORE {
            part = part.with(unit);
            continue;
        }
        let Some(next) = stage.after(joint, part) else { return false };
        stage = next;
        joint = Some(unit);
        part = Part::default();
    }
    match stage.after(joint, part) {
        Some(Stage::Language | Stage::Script | Stage::Tail) => true,
        Some(Stage::Start | Stage::Single) | None => false,
    }
}

/// 形式の受ける名前か。
///
/// # 契約
/// - 後: 空か、`-` か `_` で区切った 1 から 8 文字の英数字の部分の並びで、最初の部分が英字だけなら真 (長さの上限は無い) @kani(dwrite_locale_tags) @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (部分を数えるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn tagged(name: &[u16]) -> bool {
    if name.is_empty() {
        return true;
    }
    let mut first = true;
    let mut part = Part::default();
    for &unit in name {
        if unit != HYPHEN && unit != UNDERSCORE {
            part = part.with(unit);
            continue;
        }
        if !part.plain() || (first && part.digits != 0) {
            return false;
        }
        first = false;
        part = Part::default();
    }
    part.plain() && !(first && part.digits != 0)
}

/// DirectWrite 自身が伝統の数字を知る言語の名前か。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに、[`NATIVE`] のどれかと同じか、その後に `-` が続くなら真 @test(native_digits_follow_the_language) @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (表と比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn native(name: &[u16]) -> bool {
    for language in NATIVE {
        let mut rest = name;
        let mut same = true;
        for byte in language.bytes() {
            match rest.split_first() {
                Some((&unit, after)) if lower(unit) == u16::from(byte) => rest = after,
                Some(_) | None => {
                    same = false;
                    break;
                }
            }
        }
        if same && (rest.is_empty() || rest.first() == Some(&HYPHEN)) {
            return true;
        }
    }
    false
}

/// NLS が受けて覚えた名前 ([`folded`] の並び)。
#[derive(Debug, Default)]
pub(super) struct Names {
    seen: BTreeSet<Vec<u16>>,
}

impl Names {
    /// `name` を NLS に尋ねる。`installed` は Windows の地域の表にある名前か (小文字、`-` の区切り)。
    ///
    /// # 契約
    /// - 後: 表にあるか、前に受けたか、形の合う名前 ([`shaped`]) なら `Exact`。そうでなければ、最も後ろの `-` の前までから順に短くし、受ける名前があれば `Shortened`、無ければ `Unknown`。受けた名前は覚える @test(an_accepted_name_is_remembered_with_either_joint) @test(sake::guests dwlocale::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前はどの並びでも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &[u16], _) -> Found)]
    pub(super) fn find(&mut self, name: &[u16], installed: impl Fn(&[u16]) -> bool) -> Found {
        if self.accepts(name, &installed) {
            return Found::Exact;
        }
        for (at, unit) in name.iter().enumerate().rev() {
            if *unit != HYPHEN || at == 0 {
                continue;
            }
            if self.accepts(name.get(..at).unwrap_or_default(), &installed) {
                return Found::Shortened;
            }
        }
        Found::Unknown
    }

    /// 一つの名前を受けるか。
    ///
    /// # 契約
    /// - 後: 表にあるか、前に受けたか、形の合う名前なら真で、その名前を覚える @test(an_accepted_name_is_remembered_with_either_joint)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前はどの並びでも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &[u16], _) -> bool)]
    fn accepts(&mut self, name: &[u16], installed: impl Fn(&[u16]) -> bool) -> bool {
        if name.len() > LONGEST {
            return false;
        }
        let key: Vec<u16> = name.iter().map(|&unit| folded(unit)).collect();
        if self.seen.contains(&key) {
            return true;
        }
        if !shaped(name) && !installed(&key) {
            return false;
        }
        self.seen.insert(key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Found, Names, native, shaped, tagged};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// 受けた名前は、どちらの区切りでも覚える。受けない名前と、短くした名前の元は覚えない。
    #[test]
    fn an_accepted_name_is_remembered_with_either_joint() {
        let mut names = Names::default();
        let mut ask = |name: &str| names.find(&units(name), |key| key == units("ja-jp"));
        assert_eq!(ask("ja_JP"), Found::Exact);
        assert_eq!(ask("qa_bb"), Found::Unknown);
        assert_eq!(ask("QA-bb"), Found::Exact);
        assert_eq!(ask("qa_bb"), Found::Exact);
        assert_eq!(ask("qb-bb-bbbbbbbbb"), Found::Shortened);
        assert_eq!(ask("qb_bb"), Found::Exact);
        assert_eq!(ask("qb_bb_b"), Found::Unknown);
        assert_eq!(ask("-aa"), Found::Unknown);
        assert_eq!(ask("qc-b"), Found::Shortened);
        assert_eq!(ask("qc_b"), Found::Unknown);
    }

    /// 長さの上限は NLS だけにある。
    #[test]
    fn only_nls_limits_the_length() {
        let name = |length: usize| -> Vec<u16> { units(&"x_".repeat(64)).into_iter().take(length).collect() };
        assert!(shaped(&name(83)) && !shaped(&name(85)));
        assert!(tagged(&name(83)) && tagged(&name(85)) && !tagged(&name(84)));
    }

    /// 言語の後は `-` か終わりだけ。
    #[test]
    fn native_digits_follow_the_language() {
        for name in ["en", "EN-us", "hi-Latn-IN", "mn-MONG", "mn-Mong-CN", "pa-xx"] {
            assert!(native(&units(name)), "{name}");
        }
        for name in ["", "e", "eng", "en_US", "mn", "mn-Cyrl", "ja-JP", "enx"] {
            assert!(!native(&units(name)), "{name}");
        }
    }
}
