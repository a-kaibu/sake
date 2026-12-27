//! 渡した文 (FORMAT_MESSAGE_FROM_STRING) への差し込み。
//!
//! Windows 実機 (guest/fmtinsert.golden): `%番号` と `%番号!書式!` が引数を差し込む。番号は引数の並びの 1 からの位置で、
//! どの引数も 1 語。書式は `s` (書かなければこれ。W 版では UTF-16)・`d`・`u`・`x`・`#x`。`%%` は `%`、`%0` はそこで文を終える。
//! 差し込まない頼み (FORMAT_MESSAGE_IGNORE_INSERTS) でも `!書式!` は落ち、`%番号` と `%%` はそのまま残る。

use crate::counts::Tens;

/// 差し込む値の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Form {
    /// `s`: 語の指す文字列。
    Text,
    /// `d`。
    Signed,
    /// `u`。
    Unsigned,
    /// `x`。
    Hex,
    /// `#x`: 0 でなければ `0x` を付ける。
    Prefixed,
}

/// 文の部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// そのままの単位。
    Unit(u16),
    /// 引数の並びの `at` 番 (0 から) の差し込み。
    Insert {
        /// 位置。
        at: u32,
        /// 書き方。
        form: Form,
    },
}

/// `text` の初めの、差し込みの番号 (1 から 99) と残り。
///
/// # 契約
/// - 拒む: 数字で始まらないか 0 なら `None`
/// - 後: 二桁までの十進の番号
#[flux_rs::spec(fn(&[u16]) -> Option<(u32, &[u16])>)]
fn number(text: &[u16]) -> Option<(u32, &[u16])> {
    let digit = |unit: &u16| u8::try_from(*unit).ok().and_then(|unit| char::from(unit).to_digit(10));
    let (first, rest) = text.split_first()?;
    let first = digit(first).filter(|value| *value != 0)?;
    match rest.split_first().and_then(|(unit, rest)| Some((digit(unit)?, rest))) {
        Some((second, rest)) => Some((Tens { first, second }.value(), rest)),
        None => Some((first, rest)),
    }
}

/// 番号の後の `text` の、書き方と残り。
///
/// # 契約
/// - 拒む: 測っていない書式なら `None`
/// - 後: `!` で囲んだ書式、無ければ [`Form::Text`] で全てが残り
#[flux_rs::spec(fn(&[u16]) -> Option<(Form, &[u16])>)]
fn form(text: &[u16]) -> Option<(Form, &[u16])> {
    const MARK: u16 = 0x21;
    let Some((&MARK, inner)) = text.split_first() else {
        return Some((Form::Text, text));
    };
    let end = inner.iter().position(|unit| *unit == MARK)?;
    let (word, rest) = inner.split_at_checked(end)?;
    let (_, rest) = rest.split_first()?;
    let form = match word {
        [0x73] => Form::Text,
        [0x64] => Form::Signed,
        [0x75] => Form::Unsigned,
        [0x78] => Form::Hex,
        [0x23, 0x78] => Form::Prefixed,
        _ => return None,
    };
    Some((form, rest))
}

/// 文 `text` の部品。
///
/// # 契約
/// - 拒む: 測っていない `%` の後の字か書式か、タブの他の制御文字があれば `None`
/// - 後: 前から順の部品。`%0` から後ろは無い @test(texts_split_into_the_measured_parts)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<Part>>)]
pub fn parts(mut text: &[u16]) -> Option<Vec<Part>> {
    const PERCENT: u16 = 0x25;
    const ZERO: u16 = 0x30;
    let mut found = Vec::new();
    while let Some((unit, rest)) = text.split_first() {
        text = match (*unit, rest.split_first()) {
            (PERCENT, Some((&PERCENT, rest))) => {
                found.push(Part::Unit(PERCENT));
                rest
            }
            (PERCENT, Some((&ZERO, _))) => break,
            (PERCENT, _) => {
                let (at, rest) = number(rest)?;
                let (form, rest) = form(rest)?;
                found.push(Part::Insert { at: at.saturating_sub(1), form });
                rest
            }
            (0..=0x08 | 0x0A..=0x1F, _) => return None,
            (unit, _) => {
                found.push(Part::Unit(unit));
                rest
            }
        };
    }
    Some(found)
}

/// 差し込まない頼みの文。
///
/// # 契約
/// - 拒む: [`parts`] の拒む文か、`%0` のある文なら `None`
/// - 後: `!書式!` を除いた文 @test(texts_split_into_the_measured_parts) @test(sake::guests fmtinsert::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<u16>>)]
pub fn ignored(text: &[u16]) -> Option<Vec<u16>> {
    const END: [u16; 2] = [0x25, 0x30];
    let mut kept = Vec::new();
    for part in parts(text)? {
        match part {
            Part::Unit(0x25) => kept.extend([0x25, 0x25]),
            Part::Unit(unit) => kept.push(unit),
            Part::Insert { at, .. } => kept.extend(format!("%{}", at.saturating_add(1)).encode_utf16()),
        }
    }
    (!text.windows(2).any(|pair| pair == END)).then_some(kept)
}

/// 数 `value` の、書き方 `form` の字。
///
/// # 契約
/// - 拒む: 文字列の書き方なら `None`
/// - 後: 先頭の 0 の無い十進か小文字の十六進 @test(numbers_are_written_in_each_form) @test(sake::guests fmtinsert::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Form, u32) -> Option<String>)]
pub fn written(form: Form, value: u32) -> Option<String> {
    Some(match form {
        Form::Text => return None,
        Form::Signed => value.cast_signed().to_string(),
        Form::Unsigned => value.to_string(),
        Form::Hex => format!("{value:x}"),
        Form::Prefixed if value == 0 => "0".to_owned(),
        Form::Prefixed => format!("{value:#x}"),
    })
}

#[cfg(test)]
mod tests {
    use super::{Form, Part, ignored, parts, written};

    /// 部品の並び。
    fn split(text: &str) -> Option<Vec<Part>> {
        parts(&text.encode_utf16().collect::<Vec<u16>>())
    }

    #[test]
    fn texts_split_into_the_measured_parts() {
        let insert = |at, form| Part::Insert { at, form };
        assert_eq!(split("a%1!s!%12!u!%2"), Some(vec![Part::Unit(0x61), insert(0, Form::Text), insert(11, Form::Unsigned), insert(1, Form::Text)]));
        assert_eq!(split("%3!d!%3!x!%3!#x!"), Some(vec![insert(2, Form::Signed), insert(2, Form::Hex), insert(2, Form::Prefixed)]));
        assert_eq!(split("%%\t%0%q"), Some(vec![Part::Unit(0x25), Part::Unit(0x09)]));
        let bare = |text: &str| ignored(&text.encode_utf16().collect::<Vec<u16>>());
        assert_eq!((bare("a%1!s! %%%12"), bare("a%0")), (Some("a%1 %%%12".encode_utf16().collect()), None));
        for unmeasured in ["%", "%n", "%q", "%1!s", "%1!5d!", "%1!!", "\r\n", "\u{1}"] {
            assert_eq!(split(unmeasured), None, "{unmeasured:?}");
        }
    }

    #[test]
    fn numbers_are_written_in_each_form() {
        let all = |value| [Form::Signed, Form::Unsigned, Form::Hex, Form::Prefixed, Form::Text].map(|form| written(form, value));
        assert_eq!(all(0xFFFF_FFF0), [Some("-16".into()), Some("4294967280".into()), Some("fffffff0".into()), Some("0xfffffff0".into()), None]);
        assert_eq!(all(0), [Some("0".into()), Some("0".into()), Some("0".into()), Some("0".into()), None]);
    }

    proptest::proptest! {
        #[test]
        fn texts_without_marks_are_kept_as_they_are(units in proptest::collection::vec(0x26u16.., 0..24)) {
            proptest::prop_assert_eq!(ignored(&units), Some(units));
        }
    }
}
