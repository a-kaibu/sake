//! DirectWrite の値の範囲・準備の順・地域の名前の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::color::uncolored;
use sake_dwrite_core::units::character;
use super::fallback::{Bond, Group, Language, Link, Opening};
use sake_dwrite_core::groups::{group_at, within};
use super::real;
use super::text::measured;
use sake::win::Reply;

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

/// 名前の長さは、32 ビットに収まる全ての数でそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_name_lengths() {
    let length: usize = kani::any();
    let given = measured(length);
    assert_eq!(given.as_ref().ok().copied(), u32::try_from(length).ok());
    std::mem::forget(given);
}

/// 文字の順の三つの範囲と任意の文字で、答えの組は、その文字以下で最も後の範囲の組。初めの範囲より前には組が無い。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_fallback_groups() {
    let first: [u32; 3] = kani::any();
    let groups: [u16; 3] = kani::any();
    let [a, b, c] = first;
    kani::assume(a < b && b < c && c <= 0x10_FFFF && groups.iter().all(|group| *group < 1 << 11));
    let word = |at: usize| (first[at] << 11 | u32::from(groups[at])).to_le_bytes();
    let runs = [word(0), word(1), word(2)];
    let point: u32 = kani::any();
    let holder = (0..3).rev().find(|at| first[*at] <= point);
    assert_eq!(group_at(&runs, point), holder.map(|at| usize::from(groups[at])));
    assert_eq!(group_at(&[], point), None);
}

/// 結合しない二つの組 (二つ目は家族が無い)、結合する文字、つなぐ文字、異体字の選択の、五つの文字の表。
static LINKS: Language = Language {
    runs: &[0, 0, 0, 0, 1, 8, 0, 0, 2, 16, 0, 0, 3, 24, 0, 0, 4, 32, 0, 0],
    groups: &[
        Group { stand: Some(0), bond: Bond::Own },
        Group { stand: None, bond: Bond::Own },
        Group { stand: Some(0), bond: Bond::Mark { lead: Some(1), glue: false } },
        Group { stand: Some(0), bond: Bond::Mark { lead: None, glue: true } },
        Group { stand: None, bond: Bond::Always { lead: None, apart: &[1] } },
    ],
};

/// 任意の三つの文字の、初めの文字の範囲の組と、続く二つの文字のつながり。
#[kani::proof]
#[kani::unwind(7)]
fn dwrite_fallback_links() {
    let [first, before, now]: [u32; 3] = kani::any();
    kani::assume(first < 5 && before < 5 && now < 5);
    let opening = LINKS.opening(first);
    let key = match first {
        0 => Some(0),
        1 | 2 => Some(1),
        _ => None,
    };
    let stand = (first != 1 && first != 4).then_some(0);
    assert_eq!(opening, Opening { key, stand });
    let link = if now == 4 {
        Link::Kept
    } else if now >= 2 || before == 3 {
        Link::Held
    } else {
        Link::Free
    };
    assert_eq!(LINKS.link(before, now), link);
    let same = match now {
        0 => key == Some(0),
        1 | 2 => key == Some(1),
        _ => false,
    };
    let follows = match link {
        Link::Free => same,
        Link::Held => stand.is_some() || same,
        Link::Kept => key != Some(1),
    };
    assert_eq!(LINKS.follows(opening, before, now), follows);
}

/// 文字の順の二つの範囲と任意の文字で、範囲のどちらかに入るかを答える。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_fallback_lacks() {
    let edges: [u32; 4] = kani::any();
    let [a, b, c, d] = edges;
    kani::assume(a < b && b < c && c < d);
    let point: u32 = kani::any();
    assert_eq!(within(&edges.map(u32::to_le_bytes), point), (a <= point && point < b) || (c <= point && point < d));
    assert!(!within(&[], point));
}

/// 任意の二つの単位の初めの文字は、対の代用対なら標準の復号と同じ文字、他は単位そのもの。
#[kani::proof]
#[kani::unwind(4)]
fn dwrite_fallback_characters() {
    let units: [u16; 2] = kani::any();
    let [first, _] = units;
    let expected = match char::decode_utf16(units).next() {
        Some(Ok(point)) => (u32::from(point), point.len_utf16()),
        Some(Err(_)) | None => (u32::from(first), 1),
    };
    assert_eq!(character(&units), Some(expected));
    assert_eq!(character(&units[..1]), Some((u32::from(first), 1)));
    assert_eq!(character(&[]), None);
}

/// 色の表をどれも持たない書体だけが、色の字は無いと答える。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_color_tables() {
    let held: [bool; 4] = kani::any();
    let colored = held.iter().any(|held| *held);
    assert_eq!(uncolored(held), if colored { None } else { Some(0x8898_500C) });
}
