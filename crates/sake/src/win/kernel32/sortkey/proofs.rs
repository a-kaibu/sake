//! 並べ方のキーの部品 (一文字の重み `char_weight`、キーに足すもの `part`、終わりの既定の重みを除く `Trailing`、かなの余りの重み
//! `kana_extra`) の性質。キーの組み立てと重みの値の Windows 実機との照合は guest/sortkey.c・guest/sortkeyja.c・guest/trialmisc.c の
//! 縦断試験 (CompareStringA・lstrcmpiA・LCMapStringA は同じキーを使う)。

use super::{EXTRA_END, number, EXTRA_MARK, HIRAGANA, NORMAL_KANA, Part, Trailing, char_weight, part, Kana, KanaSize, MARKED_KANA, Rules, Script, Voicing, Weight, kana_extra, script_weight, size_weight, weight};
use crate::run::CodePage;

fn any_code_page() -> CodePage {
    if kani::any() { CodePage::Japanese } else { CodePage::Western }
}

fn any_rules() -> Rules {
    Rules { ignore_case: kani::any(), string_sort: kani::any(), numbers: kani::any(), ignore_symbols: kani::any(), code_page: any_code_page() }
}

/// 旗 NORM_IGNORECASE・SORT_STRINGSORT だけを受け、一つずつ決まりにする。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn sort_rules_of_flags() {
    let flags: u32 = kani::any();
    match Rules::of(flags, any_code_page()) {
        Some(rules) => assert_eq!(flags, u32::from(rules.ignore_case) | u32::from(rules.string_sort) << 12),
        None => assert!(flags & !0x1001 != 0),
    }
}

/// UTF-16 の列を比べる旗は、決まっていないビットと、同じことを二つの旗で頼む組だけを断る。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn linguistic_rules_of_flags() {
    let flags: u32 = kani::any();
    match Rules::linguistic(flags, any_code_page()) {
        Some(rules) => {
            assert_eq!(rules.ignore_case, flags & 0x11 != 0);
            assert_eq!((rules.string_sort, rules.numbers, rules.ignore_symbols), (flags & 0x1000 != 0, flags & 8 != 0, flags & 4 != 0));
            assert!(flags & !0x5803_103F == 0 && flags & 0x11 != 0x11 && flags & 0x22 != 0x22);
        }
        None => assert!(flags & !0x5803_103F != 0 || flags & 0x11 == 0x11 || flags & 0x22 == 0x22),
    }
}

/// 二桁までの数字の並びの重みは、数の順、同じ数なら短い方が後に並ぶ。区切りの 01 を含まない。
#[kani::proof]
#[kani::unwind(18)]
fn digit_runs_order() {
    let run = |digits: [u8; 2], short: bool| {
        let (weight, len) = number(if short { &digits[1..] } else { &digits }).unwrap();
        assert_eq!(len, if short { 1 } else { 2 });
        assert!(weight.len() % 2 == 0 && weight.iter().all(|byte| *byte != 1));
        weight
    };
    let digits: [[u8; 2]; 2] = kani::any();
    kani::assume(digits.iter().flatten().all(u8::is_ascii_digit));
    let short: [bool; 2] = kani::any();
    let value = |at: usize| (if short[at] { 0 } else { digits[at][0] - b'0' }) * 10 + (digits[at][1] - b'0');
    let expected = value(0).cmp(&value(1)).then(short[0].cmp(&short[1]));
    assert_eq!(run(digits[0], short[0]).cmp(&run(digits[1], short[1])), expected);
}

/// SORT_STRINGSORT では、どの一バイトの文字も特別の重みを持たず、持っていた (w, 12) は主の重み (06, w) になる。他の文字の重みは
/// 変わらない (guest/stringsort.ja-golden の char)。
#[kani::proof]
#[kani::unwind(3)]
fn string_sort_weights() {
    let byte: u8 = kani::any();
    let code_page = any_code_page();
    let ignore_case = kani::any();
    let plain = weight(byte & 0x7F, Rules { ignore_case, string_sort: false, numbers: false, ignore_symbols: false, code_page });
    let string = weight(byte & 0x7F, Rules { ignore_case, string_sort: true, numbers: false, ignore_symbols: false, code_page });
    match plain {
        Weight::Special([value, kind]) => {
            assert_eq!(kind, 0x12);
            assert_eq!(string, Weight::Primary([0x06, value]));
        }
        kept => assert_eq!(string, kept),
    }
}

/// ASCII の大文字を小文字にする。
fn lower(byte: u8) -> u8 {
    if byte.is_ascii_uppercase() { byte | 0x20 } else { byte }
}

/// 一バイトの文字は 0x01 から 0x7F だけが測った文字 (両方の地域) と、日本語の地域の列の終わりの先頭のバイト (U+30FB の全角の重み)。
/// NORM_IGNORECASE では大文字は小文字と同じものをキーに足し、区別の重みと大文字と小文字の重みは 02・05・12・03 のどれか。
#[kani::proof]
#[kani::unwind(3)]
fn sort_key_shape_and_case() {
    let byte: u8 = kani::any();
    let rules = any_rules();
    let found = char_weight(&[byte], 0, rules);
    let lone = rules.code_page == CodePage::Japanese && matches!(byte, 0x81..=0x9F | 0xE0..=0xFC);
    assert_eq!(found.is_some(), lone || (byte != 0 && byte < 0x80));
    if lone {
        assert_eq!(found, Some((Weight::Wide([0x0A, 0x0E]), 1)));
        return;
    }
    let Some((weight, len)) = found else { return };
    assert_eq!(len, 1);
    let Some((folded, _)) = char_weight(&[lower(byte)], 0, rules) else { panic!("小文字が測っていない") };
    assert_eq!(part(weight, true), part(folded, true));
    match part(weight, false) {
        Part::Unmeasured => panic!("測った文字が Unmeasured"),
        Part::Special(_) => {}
        Part::Counted { mark, case, kana, .. } => {
            assert!(mark == 0x02 || mark == 0x05);
            assert!(case == 0x02 || case == 0x12 || case == 0x03);
            assert!(kana.is_none());
        }
    }
}

/// 主の重みだけの一文字は、区別の重みと大文字と小文字の重みが既定 (02) で余りの重みも無く、キーに足すものは主の重みだけで
/// 違う (キーは主の重みの欄から始まるので、その順に並ぶ。キーの全体の形は guest/sortkey.c の縦断試験)。大文字の重みは小文字と
/// 同じ主の重みを持つ。
#[kani::proof]
#[kani::unwind(3)]
fn sort_order_follows_primary_weights() {
    let byte: u8 = kani::any();
    let rules = any_rules();
    if let Weight::Primary(primary) = weight(byte & 0x7F, rules) {
        assert_eq!(part(Weight::Primary(primary), kani::any()), Part::Counted { primary, mark: 0x02, case: 0x02, kana: None });
    }
    let upper: u8 = kani::any();
    kani::assume(upper.is_ascii_uppercase());
    match (weight(upper, rules), weight(upper | 0x20, rules)) {
        (Weight::Upper(upper), Weight::Primary(lower)) => assert_eq!(upper, lower),
        _ => panic!("大文字の重みの形が違う"),
    }
}

fn any_kana() -> Kana {
    Kana {
        primary: kani::any(),
        voicing: if kani::any() { Voicing::Voiced } else { Voicing::Plain },
        size: if kani::any() { KanaSize::Small } else { KanaSize::Normal },
        script: if kani::any() { Script::Katakana } else { Script::Hiragana },
    }
}

/// かなの余りの重みは、かなが無ければ空。かな一つなら「小さければ C4、FF、02、カタカナなら C4、FF、FF」で、普通の大きさの
/// ひらがなは FF 02 FF FF (guest/sortkeyja.ja-golden のし・た、ォは C4 FF 02 C4 FF FF)。濁点と主の重みは余りの重みに出ない。
#[kani::proof]
#[kani::unwind(8)]
fn kana_extra_shape() {
    assert!(kana_extra(Trailing::new(NORMAL_KANA), Trailing::new(HIRAGANA)).is_empty());
    let kana = any_kana();
    let (mut sizes, mut scripts) = (Trailing::new(NORMAL_KANA), Trailing::new(HIRAGANA));
    sizes.push(size_weight(kana.size));
    scripts.push(script_weight(kana.script));
    let extra = kana_extra(sizes, scripts);
    let (small, katakana) = (kana.size == KanaSize::Small, kana.script == Script::Katakana);
    let expected: &[u8] = match (small, katakana) {
        (false, false) => &[EXTRA_END, EXTRA_MARK, EXTRA_END, EXTRA_END],
        (false, true) => &[EXTRA_END, EXTRA_MARK, MARKED_KANA, EXTRA_END, EXTRA_END],
        (true, false) => &[MARKED_KANA, EXTRA_END, EXTRA_MARK, EXTRA_END, EXTRA_END],
        (true, true) => &[MARKED_KANA, EXTRA_END, EXTRA_MARK, MARKED_KANA, EXTRA_END, EXTRA_END],
    };
    assert_eq!(extra.as_slice(), expected);
}

/// 既定の重みは後ろに既定でない重みが来たときだけ書く: 三つまでの任意の重みの列で、書いた列は元の列から終わりの既定の
/// 重みを除いたもの。
#[kani::proof]
#[kani::unwind(5)]
fn trailing_weights_trim() {
    let default: u8 = kani::any();
    let weights: [u8; 3] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= weights.len());
    let [first, second, third] = weights;
    let mut trailing = Trailing::new(default);
    if count > 0 {
        trailing.push(first);
    }
    if count > 1 {
        trailing.push(second);
    }
    if count > 2 {
        trailing.push(third);
    }

    // All 0..=3 input lengths and all byte values still reach the real push.
    // A fixed oracle avoids a second symbolic loop over that same prefix.
    let expected: &[u8] = if count > 2 && third != default {
        &weights
    } else if count > 1 && second != default {
        &weights[..2]
    } else if count > 0 && first != default {
        &weights[..1]
    } else {
        &[]
    };
    assert_eq!(trailing.bytes.as_slice(), expected);
    assert_eq!(trailing.pending, count - expected.len());
}

/// 932 の文字の問う順の番号は 0 から 11347 の重ならない番号で、932 の文字でない値は番号を持たない。
#[kani::proof]
#[kani::unwind(2)]
fn kernel_sort_ordinal_932() {
    use super::primary::ordinal;
    let (code, other): (u16, u16) = (kani::any(), kani::any());
    let [lead, trail] = code.to_be_bytes();
    let single = lead == 0 && matches!(trail, 0x80 | 0xA0..=0xDF | 0xFD..=0xFF);
    let double = matches!(lead, 0x81..=0x9F | 0xE0..=0xFC) && matches!(trail, 0x40..=0x7E | 0x80..=0xFC);
    match ordinal(code) {
        Some(at) => {
            assert!(single || double);
            assert!(at < 68 + 60 * 188);
            assert!(single == (at < 68));
            if code != other {
                assert_ne!(ordinal(other), Some(at));
            }
        }
        None => assert!(!single && !double),
    }
}

/// 主の重みの列の順: 分かる範囲で違えばその順、切れていない短い方が先、他は決めない。入れ替えると逆の順。
#[kani::proof]
#[kani::unwind(4)]
fn kernel_sort_primary_order() {
    use super::primary::order;
    let first: [u8; 2] = [kani::any(), kani::any()];
    let second: [u8; 2] = [kani::any(), kani::any()];
    let (first_len, second_len): (usize, usize) = (kani::any(), kani::any());
    kani::assume(first_len <= 2 && second_len <= 2);
    let (first_cut, second_cut): (bool, bool) = (kani::any(), kani::any());
    let a = &first[..first_len];
    let b = &second[..second_len];
    let got = order(a, first_cut, b, second_cut);
    assert_eq!(got.map(core::cmp::Ordering::reverse), order(b, second_cut, a, first_cut));
    if !first_cut && !second_cut && a != b {
        assert_eq!(got, Some(a.cmp(b)));
    }
    if a == b {
        assert_eq!(got, None);
    }
}

/// SORT_STRINGSORT のキーの順: 残りが上のバイト 06 の重みだけなら後の欄の違いが先に決め、同じなら短い方が先。他は辞書順。
/// 入れ替えると逆の順。
#[kani::proof]
#[kani::unwind(8)]
fn string_sort_tails() {
    use super::{SEPARATOR, SYMBOL, only_symbols, string_sort_order};
    use core::cmp::Ordering;
    let shared: [u8; 2] = [kani::any(), kani::any()];
    let tail: [u8; 2] = [kani::any(), kani::any()];
    let (short_case, long_case): (u8, u8) = (kani::any(), kani::any());
    kani::assume(shared.iter().chain(&tail).all(|byte| *byte > SEPARATOR));
    kani::assume(short_case > SEPARATOR && long_case > SEPARATOR);
    let short = [shared[0], shared[1], SEPARATOR, short_case, 0];
    let long = [shared[0], shared[1], tail[0], tail[1], SEPARATOR, long_case, 0];
    let got = string_sort_order(&short, &long);
    assert_eq!(string_sort_order(&long, &short), got.reverse());
    assert_eq!(only_symbols(&tail), tail[0] == SYMBOL);
    if tail[0] == SYMBOL {
        assert_eq!(got, short_case.cmp(&long_case).then(Ordering::Less));
    } else {
        assert_eq!(got, Ordering::Less);
    }
}
