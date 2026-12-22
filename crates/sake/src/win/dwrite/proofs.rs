//! DirectWrite の値の範囲・準備の順・地域の名前の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::factory::{Method, method_of};
use super::first::{First, Work};
use super::format::{Choice, Choices, Copy, Design, Spacing, Trimming, copy};
use super::ids::{FACTORY, factory_face};
use super::locale::{Part, Stage, folded, lower, shaped, tagged};
use super::object::Face;
use super::params::{Modes, Params};
use super::real;
use crate::win::ole32::com::IID_IUNKNOWN;

/// 語の並びで比べる範囲は、単精度の比較と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_float_ranges() {
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    assert_eq!(real::positive(bits), value > 0.0);
    assert_eq!(real::not_negative(bits), value >= 0.0);
    assert_eq!(real::gamma(bits), value > 0.0 && value <= 256.0);
    assert_eq!(real::portion(bits), value >= 0.0 && value <= 1.0);
    assert_eq!(real::number(bits), !value.is_nan());
}

/// 正の値の 4 倍は単精度の掛け算と同じ語。
#[kani::proof]
#[kani::unwind(3)]
fn dwrite_four_times() {
    let bits: u32 = kani::any();
    kani::assume(real::positive(bits));
    assert_eq!(real::four_times(bits), (f32::from_bits(bits) * 4.0).to_bits());
}

/// 任意の仕事。
fn any_work() -> Work {
    match kani::any::<u8>() {
        0 => Work::Throw,
        1 => Work::Format,
        2 => Work::Params,
        _ => Work::Monitor,
    }
}

/// 任意の四つの仕事の後の五つ目が最後のエラーを 0 にするのは、その準備を済ませる仕事が前に無いときだけ。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_first_works() {
    let mut first = First::default();
    let last = any_work();
    let mut prepared = false;
    for _ in 0..4 {
        let work = any_work();
        first.does(work);
        prepared |= work == last || (work == Work::Format && last == Work::Throw) || (work == Work::Monitor && last == Work::Params);
    }
    assert_eq!(first.does(last), !prepared);
    assert!(!first.does(last));
}

/// 小数の三つの範囲と番号の範囲を全て満たす組だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_ranges() {
    let params = Params { gamma: kani::any(), contrast: kani::any(), gray: kani::any(), level: kani::any(), geometry: kani::any(), mode: kani::any(), fit: kani::any() };
    let real = |bits: u32| f32::from_bits(bits);
    let shared = real(params.gamma) > 0.0
        && real(params.gamma) <= 256.0
        && real(params.contrast) >= 0.0
        && real(params.gray) >= 0.0
        && real(params.level) >= 0.0
        && params.geometry < 3
        && params.fit < 3;
    assert_eq!(params.accepted(Modes::Old), shared && params.mode < 7);
    assert_eq!(params.accepted(Modes::New), shared && params.mode < 8);
    if params.accepted(Modes::New) {
        assert!(params.old_mode() < 7);
        assert!(params.old_mode() == params.mode || (params.mode, params.old_mode()) == (7, 5));
    }
}

/// 全ての性質。
const CHOICES: [Choice; 9] = [Choice::Text, Choice::Paragraph, Choice::Wrapping, Choice::Reading, Choice::Flow, Choice::Vertical, Choice::LastLine, Choice::Optical, Choice::Axes];
/// 番号の性質ごとの、列挙の値の数。
const COUNTS: [u32; 9] = [4, 3, 5, 4, 4, 2, u32::MAX, 2, u32::MAX];

/// 任意の二つの性質を続けて据えると、受けた値だけが、その性質だけを変える。
#[kani::proof]
#[kani::unwind(3)]
fn dwrite_choice_steps() {
    let mut choices = Choices::NEW;
    let watched: usize = kani::any();
    kani::assume(watched < 9);
    let mut expected = u32::from(CHOICES[watched] == Choice::LastLine);
    for _ in 0..2 {
        let at: usize = kani::any();
        kani::assume(at < 9);
        let given: u32 = kani::any();
        let flag = matches!(CHOICES[at], Choice::LastLine);
        let accepted = flag || matches!(CHOICES[at], Choice::Axes) || given < COUNTS[at];
        assert_eq!(choices.set(CHOICES[at], given), accepted);
        if accepted && at == watched {
            expected = if flag { u32::from(given != 0) } else { given };
        }
        assert_eq!(choices.get(CHOICES[watched]), expected);
    }
}

/// 行の間隔は、決め方の番号と、小数としての範囲で受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_spacing_ranges() {
    let spacing = Spacing { method: kani::any(), height: kani::any(), baseline: kani::any(), leading: kani::any(), gap: kani::any() };
    let (height, baseline, leading) = (f32::from_bits(spacing.height), f32::from_bits(spacing.baseline), f32::from_bits(spacing.leading));
    assert_eq!(spacing.accepted(), spacing.method < 3 && height >= 0.0 && !baseline.is_nan() && (0.0..=1.0).contains(&leading));
}

/// 切り方は、単位の番号と Unicode の範囲の文字で受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_trimming_ranges() {
    let trimming = Trimming { granularity: kani::any(), delimiter: kani::any(), count: kani::any() };
    assert_eq!(trimming.accepted(), trimming.granularity < 3 && trimming.delimiter < 0x11_0000);
}

/// フォントの選び方は、番号の範囲と正の大きさで受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_design_ranges() {
    let design = Design { weight: kani::any(), style: kani::any(), stretch: kani::any(), size: kani::any() };
    assert_eq!(design.accepted(), (1..1000).contains(&design.weight) && design.style < 3 && (1..10).contains(&design.stretch) && f32::from_bits(design.size) > 0.0);
}

/// 書く単位は入れ物を超えず、名前の全てを書くのは終わりの 0 まで入るときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_name_copy() {
    let (length, size): (u32, u32) = (kani::any(), kani::any());
    match copy(length, size) {
        Copy::Nothing => assert_eq!(size, 0),
        Copy::TooLarge => assert!(size > 0x7FFF_FFFF),
        Copy::Part(units) => assert!(size != 0 && units == size - 1 && units < length && size <= 0x7FFF_FFFF),
        Copy::Whole => assert!(length < size && size <= 0x7FFF_FFFF),
    }
}

/// 五つの方法だけがあり、NLS に尋ねるかと名前の形を見るかが分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_substitution_methods() {
    let number: u32 = kani::any();
    let expected = match number {
        2 => Some(Method::Keep),
        0 | 3 => Some(Method::Culture),
        1 | 4 => Some(Method::Script),
        _ => None,
    };
    assert_eq!(method_of(number), expected);
}

/// 任意の IID のうち、IUnknown と、dwrite.h の八つの工場の IID だけに面がある。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_factory_ids() {
    let wanted: [u8; 16] = kani::any();
    let mut factory = false;
    for id in &FACTORY {
        factory |= u128::from_le_bytes(*id) == u128::from_le_bytes(wanted);
    }
    let expected = if u128::from_le_bytes(wanted) == u128::from_le_bytes(IID_IUNKNOWN) { Some(Face::Unknown) } else { factory.then_some(Face::Main) };
    assert_eq!(factory_face(wanted), expected);
}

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
