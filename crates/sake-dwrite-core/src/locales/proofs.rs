//! 地域の名前の規則の証明。

use crate::locales::{Stage, folded, shaped, tagged};
use crate::tags::{Part, lower};

/// 全ての単位で、小文字への変換は Unicode の ASCII の範囲の変換と同じで、部分の数え方は単位の種類に従う。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_locale_units() {
    let unit: u16 = kani::any();
    let ascii = u8::try_from(unit).ok().filter(u8::is_ascii);
    let expected = ascii.map_or(unit, |byte| u16::from(byte.to_ascii_lowercase()));
    assert_eq!(lower(unit), expected);
    assert_eq!(folded(unit), if unit == 0x5F { 0x2D } else { expected });
    let part = Part { letters: kani::any(), digits: kani::any(), other: kani::any() };
    kani::assume(part.letters < 100 && part.digits < 100);
    let next = part.with(unit);
    assert_eq!(next.letters, part.letters + usize::from(ascii.is_some_and(|byte| byte.is_ascii_alphabetic())));
    assert_eq!(next.digits, part.digits + usize::from(ascii.is_some_and(|byte| byte.is_ascii_digit())));
    assert_eq!(next.other, part.other || !ascii.is_some_and(|byte| byte.is_ascii_alphanumeric()));
    let count: usize = kani::any();
    assert_eq!(part.only_letters(count), !part.other && part.digits == 0 && part.letters == count);
    assert_eq!(part.plain(), !part.other && (1..=8).contains(&(part.letters + part.digits)));
    assert_eq!(part.region(), !part.other && matches!((part.letters, part.digits), (2, 0) | (0, 3)));
}

/// 任意の所。
fn any_stage() -> Stage {
    match kani::any::<u8>() {
        0 => Stage::Start,
        1 => Stage::Language,
        2 => Stage::Script,
        3 => Stage::Single,
        _ => Stage::Tail,
    }
}

/// 一文字の部分の後と国の後はどちらの区切りにも何でも続き、言語と文字の種類の後は `-` だけに国か一文字が続く。最初へは戻らない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_locale_stages() {
    let stage = any_stage();
    let joint: Option<u16> = kani::any();
    let part = Part { letters: kani::any(), digits: kani::any(), other: kani::any() };
    let next = stage.after(joint, part);
    assert!(next != Some(Stage::Start));
    if part.other || part.letters.saturating_add(part.digits) > 8 || part.letters.saturating_add(part.digits) == 0 {
        assert_eq!(next, None);
    } else if stage == Stage::Single || stage == Stage::Tail {
        assert_eq!(next, Some(Stage::Tail));
    } else if stage != Stage::Start && joint != Some(0x2D) {
        assert_eq!(next, None);
    } else if part.digits != 0 {
        assert_eq!(next, (stage != Stage::Start && part.digits == 3 && part.letters == 0).then_some(Stage::Tail));
    } else {
        let expected = match (stage, part.letters) {
            (_, 1) => Some(Stage::Single),
            (Stage::Start, 2 | 3) => Some(Stage::Language),
            (Stage::Language, 4) => Some(Stage::Script),
            (Stage::Language | Stage::Script, 2) => Some(Stage::Tail),
            _ => None,
        };
        assert_eq!(next, expected);
    }
}

/// 名前の長さ (最も長い「言語・文字の種類」の `aa-aaaa` が収まる)。
const UNITS: usize = 7;

/// 任意の名前。単位は、規則が分ける種類 (英字・数字・二つの区切り・他) の代表から選ぶ。代表で足りるのは dwrite_locale_units が確かめる。
fn any_name() -> ([u16; UNITS], usize) {
    let mut name = [0; UNITS];
    for unit in &mut name {
        *unit = match kani::any::<u8>() {
            0 => 0x2D,
            1 => 0x5F,
            2 => 0x31,
            3 => 0x100,
            _ => 0x61,
        };
    }
    let length: usize = kani::any();
    kani::assume(length <= UNITS);
    (name, length)
}

/// 名前の `at` が区切りか (終わりも区切りとして数える)。
fn joint(name: &[u16; UNITS], length: usize, at: usize) -> bool {
    at >= length || name[at] == 0x2D || name[at] == 0x5F
}

/// 形式の名前: 空か、英数字と一つずつの区切りだけで、最初の区切りまでに数字が無く、区切りで始まりも終わりもしない。
#[kani::proof]
#[kani::unwind(9)]
fn dwrite_locale_tags() {
    let (name, length) = any_name();
    let mut expected = length == 0 || (!joint(&name, length, 0) && !joint(&name, length, length - 1));
    let mut first = true;
    for at in 0..length {
        let ends = joint(&name, length, at);
        expected &= name[at] != 0x100 && !(ends && joint(&name, length, at + 1)) && !(first && name[at] == 0x31);
        first &= !ends;
    }
    assert_eq!(tagged(&name[..length]), expected);
}

/// NLS の形: 一文字の部分か国が前にあれば部分は何でもよく、無ければ `-` に続く国・一文字・(言語の直後の) 文字の種類だけ。
#[kani::proof]
#[kani::unwind(9)]
fn dwrite_locale_shapes() {
    let (name, length) = any_name();
    let mut expected = length == 0 || (!joint(&name, length, 0) && !joint(&name, length, length - 1));
    // 読み終えた部分の数、今の部分の英字と数字の数、前に一文字の部分か国があったか、最後の部分がそれを始めた一文字か。
    let (mut parts, mut letters, mut digits, mut open, mut single) = (0, 0, 0, false, false);
    let mut hyphen = true;
    for at in 0..=length {
        if !joint(&name, length, at) {
            letters += usize::from(name[at] == 0x61);
            digits += usize::from(name[at] == 0x31);
            expected &= name[at] != 0x100;
            continue;
        }
        if open {
            expected &= letters + digits != 0 || length == 0;
            single = false;
        } else if length != 0 {
            single = (letters, digits) == (1, 0);
            let region = parts != 0 && matches!((letters, digits), (2, 0) | (0, 3));
            let named = digits == 0 && ((parts == 0 && (letters == 2 || letters == 3)) || (parts == 1 && letters == 4));
            expected &= hyphen && (single || region || named);
            open = single || region;
        }
        (letters, digits) = (0, 0);
        parts += 1;
        hyphen = at < length && name[at] == 0x2D;
    }
    assert_eq!(shaped(&name[..length]), expected && !single);
}
