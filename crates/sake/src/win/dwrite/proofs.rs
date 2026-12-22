//! DirectWrite の値の範囲・準備の順・地域の名前の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::collection::{at, model_of};
use super::face::lent_table;
use super::file::{key_of, read_key};
use super::factory::{Method, method_of};
use super::first::{First, Work};
use super::format::{Choice, Choices, Copy, Design, Format, Shown as FormatShown, Spacing, Trimming, copy};
use super::font::{Information, information};
use super::fonts::{BOLD, FamilyRow, FontRow, Look, OBLIQUE, Word, alike, font_of, texts};
use super::ids::{FACTORY, FONT_FACE, FONT_FACE_REFERENCE, FONT_FAMILY, FONT_LIST, NUMBER_SUBSTITUTION, RENDERING_PARAMS, TEXT_FORMAT, face_in, family_face, font_face_face};
use super::locale::{Part, Stage, folded, lower, shaped, tagged};
use super::matching::{Drawn, Judged, Shape, apart, dot, preferred};
use super::measure::{design_metrics, recommended, rounded};
use super::object::{Face, Lent, Model};
use super::params::{Modes, Params, Shown as ParamsShown};
use super::real;
use super::text::measured;
use crate::win::Reply;
use crate::win::gdi32::text::design::Extent;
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
        3 => Work::Monitor,
        4 => Work::Design,
        _ => Work::Table,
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
        prepared |= work == last || (work == Work::Format && last == Work::Throw) || (work == Work::Monitor && last == Work::Params) || (work == Work::Table && last == Work::Design);
    }
    assert_eq!(first.does(last), !prepared);
    assert!(!first.does(last));
}

/// 任意の描画の設定の値。
fn any_params() -> Params {
    Params { gamma: kani::any(), contrast: kani::any(), gray: kani::any(), level: kani::any(), geometry: kani::any(), mode: kani::any(), fit: kani::any() }
}

/// 小数の三つの範囲と番号の範囲を全て満たす組だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_ranges() {
    let params = any_params();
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

/// 任意の IID のうち、IUnknown と `ids` だけに面があり、IUnknown は `unknown`、`ids` は主な面。
fn answers_only(ids: &[[u8; 16]], unknown: Face) {
    let wanted: [u8; 16] = kani::any();
    let mut own = false;
    for id in ids {
        own |= u128::from_le_bytes(*id) == u128::from_le_bytes(wanted);
    }
    let expected = if u128::from_le_bytes(wanted) == u128::from_le_bytes(IID_IUNKNOWN) { Some(unknown) } else { own.then_some(Face::Main) };
    assert_eq!(face_in(ids, unknown, wanted), expected);
}

/// 工場は、IUnknown が別の面で、dwrite.h の八つの工場が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_factory_ids() {
    answers_only(&FACTORY, Face::Unknown);
}

/// 形式は、IUnknown が別の面で、四つの版が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_format_ids() {
    answers_only(&TEXT_FORMAT, Face::Unknown);
}

/// 描画の設定は、IUnknown も四つの版も主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_params_ids() {
    answers_only(&RENDERING_PARAMS, Face::Main);
}

/// 数字の置き換えは、IUnknown も自分のインターフェイスも主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_substitution_ids() {
    answers_only(&NUMBER_SUBSTITUTION, Face::Main);
}

/// 任意の IID が `ids` にあるか。
fn among(ids: &[[u8; 16]], wanted: [u8; 16]) -> bool {
    let mut found = false;
    for id in ids {
        found |= u128::from_le_bytes(*id) == u128::from_le_bytes(wanted);
    }
    found
}

/// 家族は、一覧の版が一覧の面、家族の版が主な面、IUnknown が別の面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_family_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&FONT_LIST, wanted) {
        Some(Face::List)
    } else if among(&FONT_FAMILY, wanted) {
        Some(Face::Main)
    } else {
        among(&[IID_IUNKNOWN], wanted).then_some(Face::Unknown)
    };
    assert_eq!(family_face(wanted), expected);
}

/// 書体の実体は、参照の版が参照の面、実体の版と IUnknown が主な面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_face_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&FONT_FACE_REFERENCE, wanted) {
        Some(Face::Reference)
    } else {
        (among(&FONT_FACE, wanted) || among(&[IID_IUNKNOWN], wanted)).then_some(Face::Main)
    };
    assert_eq!(font_face_face(wanted), expected);
}

/// 描画の設定の読む方法は、小数なら同じ語を ST(0) で、番号なら EAX で返す。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_params_answers() {
    let params = any_params();
    for_single(params.shown(ParamsShown::Gamma), params.gamma);
    for_single(params.shown(ParamsShown::Contrast), params.contrast);
    for_single(params.shown(ParamsShown::Gray), params.gray);
    for_single(params.shown(ParamsShown::Level), params.level);
    for_number(params.shown(ParamsShown::Geometry), params.geometry);
    for_number(params.shown(ParamsShown::Mode), params.mode);
    for_number(params.shown(ParamsShown::OldMode), if params.mode == 7 { 5 } else { params.mode });
    for_number(params.shown(ParamsShown::Fit), params.fit);
}

/// ST(0) の答え。
fn for_single(reply: Reply, bits: u32) {
    assert!(matches!(reply, Reply::ReturnSingle(given) if given == bits));
    std::mem::forget(reply);
}

/// EAX の答え。
fn for_number(reply: Reply, number: u32) {
    assert!(matches!(reply, Reply::Return(given) if given == number));
    std::mem::forget(reply);
}

/// 作った形式の読む方法は、受けた太さ・傾き・幅・大きさと、大きさの 4 倍のタブの幅を返す。
#[kani::proof]
#[kani::unwind(3)]
fn dwrite_format_answers() {
    let design = Design { weight: kani::any(), style: kani::any(), stretch: kani::any(), size: kani::any() };
    kani::assume(design.accepted());
    let format = Format::new(kani::any(), Vec::new(), Vec::new(), design);
    for_number(format.shown(FormatShown::Weight), design.weight);
    for_number(format.shown(FormatShown::Style), design.style);
    for_number(format.shown(FormatShown::Stretch), design.stretch);
    for_single(format.shown(FormatShown::Size), design.size);
    for_single(format.shown(FormatShown::Tab), (f32::from_bits(design.size) * 4.0).to_bits());
    std::mem::forget(format);
}

/// 構造体の語の並びは、行の間隔も切り方も、読んで書くと元のまま。
#[kani::proof]
#[kani::unwind(21)]
fn dwrite_format_words() {
    let spacing: [u32; 5] = kani::any();
    let read = Spacing::of(spacing);
    assert_eq!((read.method, read.height, read.baseline, read.leading, read.gap), (spacing[0], spacing[1], spacing[2], spacing[3], spacing[4]));
    assert_eq!(read.words(), spacing);
    let trimming: [u32; 3] = kani::any();
    let read = Trimming::of(trimming);
    assert_eq!((read.granularity, read.delimiter, read.count), (trimming[0], trimming[1], trimming[2]));
    assert_eq!(read.words(), trimming);
}

/// 名前の長さは、32 ビットに収まる全ての数でそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_name_lengths() {
    let length: usize = kani::any();
    let given = measured(length);
    assert_eq!(given.as_ref().ok().copied(), u32::try_from(length).ok());
    std::mem::forget(given);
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

/// 任意の形。
fn any_shape() -> Shape {
    Shape { weight: kani::any(), stretch: kani::any(), style: kani::any() }
}

/// 書体の表にありうる形: 太さは 1 から 999、幅は 1 から 9、傾きは 0 から 2。
fn listed_shape() -> Shape {
    let shape = any_shape();
    kani::assume((1..1000).contains(&shape.weight) && (1..10).contains(&shape.stretch) && (0..3).contains(&shape.style));
    shape
}

/// 矢は重み付きの差を 32 ビットに折り返したもので、差は成分ごと、内積は基底との積が成分になり、小さい矢では数学の内積と同じ。
#[kani::proof]
#[kani::unwind(13)]
fn dwrite_match_arrows() {
    let shape = any_shape();
    let wrapped = |value: i64| i32::from_le_bytes(value.to_le_bytes()[..4].try_into().unwrap());
    let arrow = shape.arrow();
    assert_eq!(arrow, [wrapped((i64::from(shape.stretch) - 5) * 1100), wrapped(i64::from(shape.style) * 700), wrapped((i64::from(shape.weight) - 400) * 5)]);
    let other: [i32; 3] = kani::any();
    let between = apart(arrow, other);
    for at in 0..3 {
        assert_eq!(between[at], wrapped(i64::from(arrow[at]) - i64::from(other[at])));
        let mut base = [0; 3];
        base[at] = 1;
        assert_eq!((dot(other, base), dot(base, other)), (other[at], other[at]));
    }
    let (left, right): ([i8; 3], [i8; 3]) = (kani::any(), kani::any());
    let expected = (0..3).map(|at| i32::from(left[at]) * i32::from(right[at])).sum::<i32>();
    assert_eq!(dot(left.map(i32::from), right.map(i32::from)), expected);
}

/// 模倣は、太さ 550 以下の書体に 550 を超えて 100 より遠い太さを頼まれたときの太字と、立った書体に傾きを頼まれたときの斜体だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_match_simulations() {
    let (shape, wanted) = (listed_shape(), any_shape());
    let made = shape.drawn(wanted);
    let bold = wanted.weight > 550 && shape.weight <= 550 && i64::from(wanted.weight) - i64::from(shape.weight) > 100;
    let oblique = wanted.style != 0 && shape.style == 0;
    assert_eq!(made.simulations, if bold { BOLD } else { 0 } + if oblique { OBLIQUE } else { 0 });
    assert_eq!(made.shape, Shape { weight: if bold { 700 } else { shape.weight }, stretch: shape.stretch, style: if oblique { 1 } else { shape.style } });
    assert_eq!(shape.simulated(made.simulations), made.shape);
}

/// 任意の合い方の二つの書体は、互いに合うことも、自分より合うことも無く、形が違えば片方が合い、本物の太字は同じ幅と傾きの模倣の太字に勝つ。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_match_order() {
    let wanted = any_shape();
    let judged = || Judged { gap: kani::any(), toward: kani::any() };
    let a = (listed_shape().drawn(wanted), judged());
    let b = (listed_shape().drawn(wanted), judged());
    assert!(!preferred(a, a));
    assert!(!(preferred(a, b) && preferred(b, a)));
    let (left, right) = (a.0, b.0);
    if left.shape != right.shape {
        assert!(preferred(a, b) || preferred(b, a));
    }
    let alike = (left.shape.stretch, left.shape.style) == (right.shape.stretch, right.shape.style);
    if alike && left.simulations & BOLD == 0 && left.shape.weight > 550 && right.simulations & BOLD != 0 {
        assert!(preferred(a, b));
    }
}

/// 家族の分け方の番号は、0 だけが活字の家族。
#[kani::proof]
fn dwrite_family_models() {
    let number: u32 = kani::any();
    assert_eq!(model_of(number) == Model::Typographic, number == 0);
}

/// 情報の文字列の番号は、1 から 19 が名前表の番号、20 と 21 が meta の印で、他には無い。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_information_ids() {
    /// 番号 1 から 19 の名前表の番号。
    const NAMES: [u16; 19] = [0, 5, 7, 8, 9, 12, 10, 11, 13, 14, 1, 2, 16, 17, 19, 4, 6, 20, 21];
    let id: u32 = kani::any();
    let expected = match id {
        1..=19 => Some(Information::Name(NAMES[usize::try_from(id - 1).unwrap()])),
        20 => Some(Information::Scripts(*b"dlng")),
        21 => Some(Information::Scripts(*b"slng")),
        _ => None,
    };
    assert_eq!(information(id), expected);
}

/// 設計の寸法は、送りから箱と余白を引いた残りで、余白と箱の和が送りに戻る。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_design_metrics() {
    let extent = Extent { bounds: kani::any(), width: kani::any(), height: kani::any(), top: kani::any() };
    let [left, low, right, high] = extent.bounds.map(i32::from);
    let [lead, width, trail, top, height, below, origin] = design_metrics(extent);
    assert_eq!((lead, width, top, height), (left, i32::from(extent.width), i32::from(extent.top), i32::from(extent.height)));
    assert_eq!(lead + (right - left) + trail, width);
    assert_eq!(top + (high - low) + below, height);
    assert_eq!(origin, top + high);
}

/// 丸めは、半分を足した単精度の和を超えない最大の整数。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_rounding() {
    let value: f32 = kani::any();
    kani::assume(value.is_finite());
    let (sum, made) = (value + 0.5, rounded(value));
    assert!(made <= sum && made == made.trunc());
    assert!(sum.abs() >= 8_388_608.0 || sum < made + 1.0);
}

/// 勧める方法は、設定、100 画素以上の輪郭、GDI の測り方、gasp の印の順に決まる。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_recommended_modes() {
    /// 版 1、二つの行: 8 画素まで 2、残りは 10 (縦も滑らか)。
    const GASP: [u8; 12] = [0, 1, 0, 2, 0, 8, 0, 2, 0xFF, 0xFF, 0, 10];
    let (chosen, em, measuring): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let pixels = f32::from_bits(em);
    let expected = if chosen != 0 {
        Some(chosen)
    } else if pixels >= 100.0 {
        Some(6)
    } else {
        match measuring {
            0 => Some(if pixels >= 8.5 { 5 } else { 4 }),
            1 => Some(2),
            2 => Some(3),
            _ => None,
        }
    };
    assert_eq!(recommended(chosen, (em, 1.0f32.to_bits()), measuring, &GASP), expected);
}

/// 名前と形の決まった行。`instance` が書体の番号、`simulations` が模倣。
const fn drawn_row(instance: u32, simulations: u32) -> FontRow {
    let shape = Shape { weight: 400, stretch: 5, style: 0 };
    FontRow { instance, shape, simulations, symbol: 0, metrics: [0; 10], names: &[], kind: 1, index: 0, faces: 1, glyphs: 1, path: "" }
}

/// 書体の答える番号は行の値で、太さ・幅・傾きと模倣だけが足した模倣で変わる。
#[kani::proof]
fn dwrite_look_answers() {
    let mut row = drawn_row(0, kani::any());
    row.shape = any_shape();
    (row.symbol, row.kind, row.index, row.glyphs) = (kani::any(), kani::any(), kani::any(), kani::any());
    let row: &'static FontRow = Box::leak(Box::new(row));
    let added: u32 = kani::any();
    let look = Look { row, added };
    let signed = |word| look.look_number(word).cast_signed();
    let shape = Shape { weight: signed(Word::Weight), stretch: signed(Word::Stretch), style: signed(Word::Style) };
    assert_eq!(shape, row.shape.simulated(added));
    assert_eq!(look.look_number(Word::Simulations), row.simulations | added);
    assert_eq!((look.look_number(Word::Symbol), look.look_number(Word::Kind), look.look_number(Word::Index), look.look_number(Word::Glyphs)), (row.symbol, row.kind, row.index, row.glyphs));
}

/// 模倣の行と模倣していない行を持つ家族から、どの書体の鍵でも、鍵の同じ書体を選ぶ。無い書体は選ばない。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_face_keys() {
    static ROWS: [FontRow; 4] = [drawn_row(0, 0), drawn_row(0, OBLIQUE), drawn_row(1, 0), drawn_row(2, 0)];
    static FAMILIES: [FamilyRow; 2] = [FamilyRow { names: &[], fonts: &[&ROWS[0], &ROWS[1]], real: &[&ROWS[0]] }, FamilyRow { names: &[], fonts: &[&ROWS[2]], real: &[&ROWS[2]] }];
    let at: usize = kani::any();
    kani::assume(at < ROWS.len());
    let added: u32 = kani::any();
    kani::assume(added <= BOLD | OBLIQUE && (ROWS[at].simulations == 0 || added == 0));
    let key = Look { row: &ROWS[at], added }.key();
    match font_of(&FAMILIES, key) {
        Some((family, look)) => assert!(look.key() == key && family.fonts.iter().any(|row| core::ptr::eq(*row, look.row))),
        None => assert_eq!(at, 3),
    }
}

/// 並びの番号は、中ならその要素、外なら無い。
#[kani::proof]
fn dwrite_row_index() {
    let rows: [u8; 3] = kani::any();
    let index: u32 = kani::any();
    let expected = match index {
        0 => Some(&rows[0]),
        1 => Some(&rows[1]),
        2 => Some(&rows[2]),
        _ => None,
    };
    assert_eq!(at(&rows, index), expected);
}

/// ASCII の名前は、大文字と小文字だけの違いなら同じで、他の違いと長さの違いは別の名前。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_names_alike() {
    let bytes: [u8; 2] = kani::any();
    let given: [u8; 2] = kani::any();
    kani::assume(bytes.is_ascii() && given.is_ascii());
    let name = core::str::from_utf8(&bytes).unwrap();
    let units = given.map(u16::from);
    assert_eq!(alike(name, &units), bytes.eq_ignore_ascii_case(&given));
    assert!(!alike(name, &units[..1]));
}

/// 表の文字列の写しは、地域がそのままで、ASCII の文字列なら単位が文字の番号。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_table_texts() {
    let bytes: [u8; 2] = kani::any();
    kani::assume(bytes.is_ascii());
    let text: &'static str = Box::leak(String::from_utf8(bytes.to_vec()).unwrap().into_boxed_str());
    let copied = texts(Box::leak(Box::new([("x", text)])));
    assert_eq!(copied.len(), 1);
    assert!(copied[0].0 == "x" && copied[0].1.len() == 2);
    assert!(copied[0].1[0] == u16::from(bytes[0]) && copied[0].1[1] == u16::from(bytes[1]));
}

/// 渡した表は名前だけで見つかり、見つかるのは名前の同じ表。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_lent_tables() {
    let tables: [Lent; 3] = core::array::from_fn(|_| Lent { tag: kani::any(), base: kani::any(), size: kani::any() });
    let tag: u32 = kani::any();
    match lent_table(&tables, tag) {
        Some(found) => assert!(found.tag == tag && tables.contains(&found)),
        None => assert!(tables.iter().all(|known| known.tag != tag)),
    }
}

/// 鍵は時刻と 0 で終わる並びのときだけ読め、時刻がそのままで、置き場所の外の道筋の鍵は道筋に戻る。
#[kani::proof]
#[kani::unwind(19)]
fn dwrite_file_keys() {
    let key: [u8; 14] = kani::any();
    let size: usize = kani::any();
    kani::assume(size <= key.len());
    let read = read_key(&key[..size]);
    let ends = size >= 10 && size % 2 == 0 && key[size - 2] == 0 && key[size - 1] == 0;
    assert_eq!(read.is_some(), ends);
    if let Some((time, path)) = read {
        assert_eq!(time.to_le_bytes(), key[..8]);
        assert_eq!(path.len() >= 17, key[8] == b'*' && key[9] == 0);
    }
    let time: u64 = kani::any();
    let written = key_of(time, "D:");
    assert!(read_key(&written).is_some_and(|(back, path)| back == time && path == [0x44, 0x3A]));
}
