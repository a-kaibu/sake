//! 部分文字列を探す規則 ([`super::rules`]) の性質。Windows 実機との照合は格子 (guest/strgrid.h) と表 (guest/strfold0.c から
//! strfold7.c・guest/strkind.c) の試験 (find/tests.rs)。

use super::offset;
use super::rules::{Before, Letter, MarkGroup, Weight, before, begins, mark_group, same};

/// 任意の組。
fn group() -> MarkGroup {
    match kani::any::<u8>() % 7 {
        0 => MarkGroup::Long,
        1 => MarkGroup::HalfLong,
        2 => MarkGroup::Repeat,
        3 => MarkGroup::Voiced,
        4 => MarkGroup::Ditto,
        5 => MarkGroup::Double,
        _ => MarkGroup::Yi,
    }
}

/// 任意の字 (同じ単位の字は同じ仲間と働きを持つとは限らない: 性質は字の値だけから出る)。
fn letter() -> Letter {
    let weight = match kani::any::<u8>() % 4 {
        0 => Weight::Plain,
        1 => Weight::Ignored,
        2 => Weight::Mark(group()),
        _ => Weight::Loose,
    };
    Letter { unit: kani::any(), class: kani::any(), weight }
}

/// 印の単位はかなにも元の字にも記号にもならず、印でない単位の組は無い。かなでない字の後で前の字と同じ重みになるのは、長音と
/// 繰り返しだけ。
#[kani::proof]
fn find_mark_groups() {
    let unit: u16 = kani::any();
    let group = mark_group(unit);
    if group.is_some() {
        assert!(before(unit) == Before::Unmeasured);
    }
    if (0x3041..=0x3096).contains(&unit) || (0x30A1..=0x30FA).contains(&unit) {
        assert!(before(unit) == Before::Kana);
    }
    if let Some(group) = group {
        assert!(group.copies() == matches!(unit, 0x2015 | 0x30FC | 0x30FD | 0x309D | 0xFF70 | 0x3031 | 0x3033 | 0x3035));
    }
}

/// 字の重みの比べ方は左右を入れ替えても同じで、同じ単位はいつも同じ、平らな字どうしは仲間だけで決まる。
#[kani::proof]
fn find_same_weight() {
    let previous = if kani::any() { Some(letter()) } else { None };
    let (a, b) = (letter(), letter());
    let answer = same(previous, a, b);
    assert!(answer == same(previous, b, a));
    if a.unit == b.unit {
        assert!(answer == Some(true));
    } else if a.weight == Weight::Plain && b.weight == Weight::Plain {
        assert!(answer == Some(a.class == b.class));
    }
}

/// 長さ 0 から 3 の任意の列どうしで止まらない。平らな字だけの列は、長さが揃って全ての仲間が同じときだけ同じ。初めの字の仲間が違えば
/// 他の字が何でも偽。自分と同じ列はいつも同じ。
#[kani::proof]
#[kani::unwind(5)]
fn find_equal_letters() {
    let text = [letter(), letter(), letter()];
    let wanted = [letter(), letter(), letter()];
    for len in 1..=3usize {
        for sought in 1..=3usize {
            let (left, right) = (&text[..len], &wanted[..sought]);
            let answer = begins(left, right);
            if text[0].class != wanted[0].class {
                assert!(answer == Some(false));
            }
            let mut plain = true;
            let mut equal = len >= sought;
            for at in 0..3 {
                plain = plain && text[at].weight == Weight::Plain && wanted[at].weight == Weight::Plain;
                equal = equal && (at >= sought || text[at].unit == wanted[at].unit || text[at].class == wanted[at].class);
            }
            if plain && text[0].class == wanted[0].class {
                assert!(answer == Some(equal));
            }
        }
        assert!(begins(&text[..len], &text[..len]) == Some(true));
    }
    assert!(begins(&text, &[]) == Some(true));
}

/// 終わりの位置は、文字列の中の単位の境のアドレスのときだけあり、その位置のアドレスは終わりの引数に戻る。
#[kani::proof]
fn find_last_offsets() {
    let (text, last): (u32, u32) = (kani::any(), kani::any());
    let len: usize = kani::any_where(|&len: &usize| len <= 0x1000_0000);
    let wide: bool = kani::any();
    if let Some(at) = offset(text, last, len, wide) {
        assert!(at <= len);
        let bytes = if wide { at * 2 } else { at };
        assert!(u64::from(text) + bytes as u64 == u64::from(last));
    } else {
        assert!(last < text || (wide && (last - text) % 2 == 1) || (last - text) as usize / if wide { 2 } else { 1 } > len);
    }
}
