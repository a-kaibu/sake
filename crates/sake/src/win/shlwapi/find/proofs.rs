//! 部分文字列を探す規則 ([`super::rules`]) の性質。Windows 実機との照合は格子 (guest/strgrid.h) と表 (guest/strfold0.c から
//! strfold7.c・strsame.c・strkind.c・strmark.c) の試験 (find/tests.rs)。

use super::{Piece, offset, units_of};
use super::rules::{Before, First, Letter, MarkGroup, Previous, Weight, after, before, begins, mark_group, same, same_alone};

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

/// 任意の、印の前の種類。
fn kind() -> Before {
    match kani::any::<u8>() % 4 {
        0 => Before::Kana,
        1 => Before::Base(kani::any()),
        2 => Before::Sign,
        _ => Before::Unmeasured,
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
    Letter { code: kani::any(), unit: kani::any(), class: kani::any(), weight, before: kind() }
}

/// 印の単位の前の種類は測っていない (印の後の印は [`Previous::Marked`] が見る)。かなと漢字と英字の種類は決まりのとおりで、前の字と
/// 同じ重みになるのは長音と繰り返しだけ。
#[kani::proof]
#[kani::unwind(2)]
fn find_mark_groups() {
    let unit: u16 = kani::any();
    let japanese: bool = kani::any();
    let kind = before(unit, japanese);
    if let Some(group) = mark_group(unit) {
        assert!(kind == Before::Unmeasured);
        assert!(group.copies() == matches!(unit, 0x2015 | 0x30FC | 0x30FD | 0x309D | 0xFF70 | 0x3031 | 0x3033 | 0x3035));
    }
    if (0x3041..=0x3096).contains(&unit) || (0x30A1..=0x30FA).contains(&unit) {
        assert!(kind == Before::Kana);
    }
    if (0x4E00..=0x9FFF).contains(&unit) {
        assert!(kind == if japanese { Before::Base(unit) } else { Before::Sign });
    }
    if (0x41..=0x5A).contains(&unit) {
        assert!(kind == Before::Base(unit + 0x20));
    }
}

/// 字の重みの比べ方も、その後の様子も、左右を入れ替えて同じ。同じ単位はいつも同じ、平らな字どうしは仲間だけで決まる。
#[kani::proof]
#[kani::unwind(2)]
fn find_same_weight() {
    let previous = match kani::any::<u8>() % 3 {
        0 => Previous::Start,
        1 => Previous::Letter(kind()),
        _ => Previous::Marked,
    };
    let (a, b) = (letter(), letter());
    let answer = same(previous, a, b);
    assert!(answer == same(previous, b, a));
    assert!(after(previous, a, b) == after(previous, b, a));
    if a.unit == b.unit {
        assert!(answer == Some(true));
    } else if a.weight == Weight::Plain && b.weight == Weight::Plain {
        assert!(answer == Some(a.class == b.class));
    }
    assert!(same_alone(a, b) == same_alone(b, a));
    if a.unit == b.unit || a.class == b.class && !matches!(a.weight, Weight::Mark(_)) && !matches!(b.weight, Weight::Mark(_)) {
        assert!(same_alone(a, b));
    }
}

/// 長さ `len` と `sought` の任意の列どうしで止まらない (切るのは呼ぶ側なので、探す側より長い列は違う)。初めの字が選び方で違えば他の字が何でも偽。平らな字だけの列は、探す側が
/// 長くなくて全ての字の単位か仲間が同じときだけ同じ。自分と同じ列はいつも同じ。
fn equal(len: usize, sought: usize) {
    let text = [letter(), letter()];
    let wanted = [letter(), letter()];
    let first = match kani::any::<u8>() % 3 {
        0 => First::Alone,
        1 => First::Unit,
        _ => First::Class,
    };
    let answer = begins(&text[..len], &wanted[..sought], first);
    let candidate = match first {
        First::Alone | First::Unit => text[0].code == wanted[0].code,
        First::Class => text[0].class == wanted[0].class,
    };
    let mut plain = true;
    let mut same = if first == First::Alone { len >= sought } else { len == sought };
    for at in 0..2 {
        plain = plain && (at >= len || text[at].weight == Weight::Plain) && (at >= sought || wanted[at].weight == Weight::Plain);
        same = same && (at >= sought || at >= len || text[at].unit == wanted[at].unit || text[at].class == wanted[at].class);
    }
    if first == First::Alone {
        assert!(answer.is_some());
    }
    if !candidate {
        assert!(answer == Some(false));
    } else if plain {
        assert!(answer == Some(same));
    }
    assert!(begins(&text[..len], &text[..len], first) == Some(true));
    assert!(begins(&text[..len], &[], first) == Some(true));
}

/// 一字の列と、一字か二字の列 ([`equal`])。
#[kani::proof]
#[kani::unwind(4)]
fn find_equal_one() {
    equal(1, 1);
    equal(1, 2);
}

/// 二字の列と、一字か二字の列 ([`equal`])。
#[kani::proof]
#[kani::unwind(4)]
fn find_equal_two() {
    equal(2, 1);
    equal(2, 2);
}

/// 字の列の長さは、終わりの字の初めと幅の和。
#[kani::proof]
#[kani::unwind(3)]
fn find_window_lengths() {
    let at: usize = kani::any();
    kani::assume(at < 0x1_0000);
    let pair: bool = kani::any();
    let piece = Piece { at, code: kani::any(), unit: kani::any(), head: kani::any(), pair };
    assert!(piece.width() == if pair { 2 } else { 1 });
    assert!(units_of(&[piece]) == at + piece.width());
    assert!(units_of(&[]) == 0);
}

/// 終わりの位置は、文字列の中の単位の境のアドレスのときだけあり、その位置のアドレスは終わりの引数に戻る。
#[kani::proof]
#[kani::unwind(2)]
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
