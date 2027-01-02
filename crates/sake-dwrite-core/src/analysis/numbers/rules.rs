//! 数字の置き換え方と、置き換える数字を決める規則 (docs/measured/dwrite.md「数字の置き換え」)。
//!
//! 置き換え方は地域と方法で決まる。文脈の置き換えは、前の最も近い強い字がその地域の用字系の字なら置き換える。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::units::character;

#[cfg(test)]
mod tests;

/// 文脈の置き換えの地域の用字系。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Script {
    /// 用字系の字が文脈にならない地域 (de-DE など)。
    Unlettered,
    /// アラビア文字とシリア文字。右から左。
    Arabic,
    /// デーバナーガリー文字。
    Devanagari,
    /// ベンガル文字。
    Bengali,
    /// グルムキー文字。
    Gurmukhi,
    /// グジャラート文字。
    Gujarati,
    /// オリヤー文字。
    Oriya,
    /// タミル文字。
    Tamil,
    /// テルグ文字。
    Telugu,
    /// カンナダ文字。
    Kannada,
    /// マラヤーラム文字。
    Malayalam,
    /// タイ文字。
    Thai,
    /// ラオ文字。
    Lao,
    /// チベット文字。
    Tibetan,
    /// ミャンマー文字。
    Myanmar,
    /// クメール文字。
    Khmer,
    /// モンゴル文字。
    Mongolian,
    /// 漢字。
    Han,
    /// ンコ文字。
    Nko,
}

/// 置き換え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Digits {
    /// 置き換えない。
    Keep,
    /// 全ての数字を置き換える。
    All,
    /// 前の文脈が地域の用字系の数字を置き換える。
    Context(Script),
}

include!(concat!(env!("OUT_DIR"), "/number_locale_table.rs"));
include!(concat!(env!("OUT_DIR"), "/number_strong_table.rs"));

/// 方法 `method` (DWRITE_NUMBER_SUBSTITUTION_METHOD) と地域の名前 `name` の置き換え方。表に無い名前は、後ろの部分を除いた名前にする。
///
/// # 契約
/// - 後: 置き換えない方法と、表の地域に当たらない名前は [`Digits::Keep`] @test(tests::a_name_takes_the_rule_of_its_language) @test(sake::guests dwnum::the_default_host_matches_windows) @test(sake::guests dwnuml::the_default_host_matches_windows)
#[must_use]
pub fn digits_of(method: u32, name: &[u16]) -> Digits {
    let column = match method {
        0 => 0,
        1 => 1,
        3 => 2,
        4 => 3,
        _ => return Digits::Keep,
    };
    let mut folded = String::with_capacity(name.len());
    for unit in name {
        let Ok(byte) = u8::try_from(*unit) else { return Digits::Keep };
        folded.push(if byte == b'_' { '-' } else { char::from(byte.to_ascii_lowercase()) });
    }
    let mut rest = folded.as_str();
    loop {
        if let Ok(at) = LOCALES.binary_search_by(|(known, _)| (*known).cmp(rest)) {
            return LOCALES.get(at).and_then(|(_, methods)| methods.get(column)).copied().absent(Absent::PastEnd, Digits::Keep);
        }
        let Some((shorter, _)) = rest.rsplit_once('-') else { return Digits::Keep };
        rest = shorter;
    }
}

/// 文脈を決める字。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Mark {
    /// 用字系の字 (アラビア文字の印 U+061C を含む)。
    Letter(Script),
    /// U+202A。
    LeftToRight,
    /// U+202B。
    RightToLeft,
}

/// 字の、文脈への働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 文脈を変えない。
    Keep,
    /// 段落の区切り。文脈を初めに戻す。
    Reset,
    /// 文脈を決める。
    Set(Mark),
}

/// 字 `point` の働き。
///
/// # 契約
/// - 後: 段落の区切りは [`Effect::Reset`]、強い字は [`Effect::Set`] @test(tests::separators_reset_the_context) @test(sake::guests dwnum::the_default_host_matches_windows)
#[must_use]
pub fn effect_of(point: u32) -> Effect {
    match point {
        0x0A..=0x0D | 0x85 | 0x2028 | 0x2029 => Effect::Reset,
        0x061C => Effect::Set(Mark::Letter(Script::Arabic)),
        0x202A => Effect::Set(Mark::LeftToRight),
        0x202B => Effect::Set(Mark::RightToLeft),
        _ => {
            let after = STRONG.partition_point(|(first, _, _)| *first <= point);
            let holding = after.checked_sub(1).and_then(|at| STRONG.get(at)).filter(|(_, last, _)| point <= *last);
            holding.map(|(_, _, script)| Effect::Set(Mark::Letter(*script))).absent(Absent::NotFound, Effect::Keep)
        }
    }
}

/// 用字系 `script` の文脈の置き換えで、直前の強い字が `mark` (無ければ段落の初め) の数字を置き換えるか。`rtl` は段落が右から左か。
///
/// # 契約
/// - 後: 段落の初めは、アラビア文字なら段落の向き、他は置き換える。強い字の後は、地域の用字系の字なら置き換える @test(tests::the_context_follows_the_last_strong_letter) @test(sake::guests dwnum::the_default_host_matches_windows) @test(sake::guests dwnuml::the_default_host_matches_windows)
#[must_use]
pub fn in_context(script: Script, mark: Option<Mark>, rtl: bool) -> bool {
    match mark {
        None => script != Script::Arabic || rtl,
        Some(Mark::Letter(letter)) => letter == script && script != Script::Unlettered,
        Some(Mark::LeftToRight) => script != Script::Arabic,
        Some(Mark::RightToLeft) => true,
    }
}

/// 単位 `text` の字を順に読み、`mark` を進めながら、`chunk` の範囲の置き換える数字と区切りの並び (位置と長さ) を作る。`chunk` の前の字は
/// `mark` に読み込み済みとする。
///
/// # 契約
/// - 後: 並びは `chunk` の中で位置の順で重ならない @test(tests::runs_stay_in_the_chunk) @test(sake::guests dwnum::the_default_host_matches_windows)
pub fn runs(text: &[u16], chunk: core::ops::Range<usize>, digits: Digits, rtl: bool, mark: &mut Option<Mark>) -> Vec<(usize, usize)> {
    let mut replaced = Vec::with_capacity(chunk.len());
    for at in chunk.clone() {
        let rest = text.get(at..).absent(Absent::PastEnd, &[]);
        let unit = rest.first().copied().absent(Absent::PastEnd, 0);
        // 代用の組の後ろの単位は、前の単位で読んだ。
        let trailing = (0xDC00..=0xDFFF).contains(&unit) && at.checked_sub(1).and_then(|before| text.get(before)).is_some_and(|before| (0xD800..=0xDBFF).contains(before));
        if let Some((point, _)) = character(rest).filter(|_| !trailing) {
            match effect_of(point) {
                Effect::Keep => {}
                Effect::Reset => *mark = None,
                Effect::Set(next) => *mark = Some(next),
            }
        }
        let shown = match digits {
            Digits::Keep => false,
            Digits::All => true,
            Digits::Context(script) => in_context(script, *mark, rtl),
        };
        replaced.push(shown && (u16::from(b'0')..=u16::from(b'9')).contains(&unit));
    }
    // 数字の直後の % と、数字に挟まれた , と . も置き換える。
    let is_digit = |offset: usize| replaced.get(offset).copied().absent(Absent::PastEnd, false);
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (offset, at) in chunk.enumerate() {
        let unit = text.get(at).copied().absent(Absent::PastEnd, 0);
        let after_digit = offset.checked_sub(1).is_some_and(is_digit);
        let percent = unit == u16::from(b'%') && after_digit;
        let between = (unit == u16::from(b',') || unit == u16::from(b'.')) && after_digit && is_digit(offset.saturating_add(1));
        if !(is_digit(offset) || percent || between) {
            continue;
        }
        match found.last_mut() {
            Some((start, length)) if start.saturating_add(*length) == at => *length = length.saturating_add(1),
            Some(_) | None => found.push((at, 1)),
        }
    }
    found
}
