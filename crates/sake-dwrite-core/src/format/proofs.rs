//! 形式の値の範囲と読む方法の証明。

use sake_winapi::step::Answer;

use super::{Choice, Choices, Copy, Design, Format, Room, Shown, Spacing, Trimming, copy};

/// 全ての性質。
const CHOICES: [Choice; 9] = [Choice::Text, Choice::Paragraph, Choice::Wrapping, Choice::Reading, Choice::Flow, Choice::Vertical, Choice::LastLine, Choice::Optical, Choice::Axes];
/// 番号の性質ごとの、列挙の値の数。
const COUNTS: [u32; 9] = [4, 3, 5, 4, 4, 2, u32::MAX, 2, u32::MAX];

/// ST(0) の答え。
fn for_single(answer: Answer, bits: u32) {
    assert!(answer.single && answer.value == bits);
}

/// EAX の答え。
fn for_number(answer: Answer, number: u32) {
    assert!(!answer.single && answer.value == number);
}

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
    match copy(length, Room(size)) {
        Copy::Nothing => assert_eq!(size, 0),
        Copy::TooLarge => assert!(size > 0x7FFF_FFFF),
        Copy::Part(units) => assert!(size != 0 && units == size - 1 && units < length && size <= 0x7FFF_FFFF),
        Copy::Whole => assert!(length < size && size <= 0x7FFF_FFFF),
    }
}

/// 作った形式の読む方法は、受けた太さ・傾き・幅・大きさと、大きさの 4 倍のタブの幅を返す。
#[kani::proof]
#[kani::unwind(3)]
fn dwrite_format_answers() {
    let design = Design { weight: kani::any(), style: kani::any(), stretch: kani::any(), size: kani::any() };
    kani::assume(design.accepted());
    let format = Format::new(kani::any(), Vec::new(), Vec::new(), design);
    for_number(format.shown(Shown::Weight), design.weight);
    for_number(format.shown(Shown::Style), design.style);
    for_number(format.shown(Shown::Stretch), design.stretch);
    for_single(format.shown(Shown::Size), design.size);
    for_single(format.shown(Shown::Tab), (f32::from_bits(design.size) * 4.0).to_bits());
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
