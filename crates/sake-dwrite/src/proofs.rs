//! DirectWrite の値の範囲・準備の順・地域の名前の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::color::uncolored;
use super::factory::{Method, method_of};
use sake_dwrite_core::units::character;
use super::fallback::{Bond, Group, Language, Link, Opening};
use sake_dwrite_core::groups::{group_at, within};
use super::first::{First, Work};
use super::ids::{FACTORY, FONT, FONT_COLLECTION, FONT_FACE, FONT_FACE_REFERENCE, FONT_FALLBACK, FONT_FAMILY, FONT_FILE, FONT_FILE_LOADER, FONT_LIST, LOCALIZED_STRINGS, NUMBER_SUBSTITUTION, RENDERING_PARAMS, TEXT_FORMAT, TEXT_LAYOUT, face_in, family_face, font_face_face, layout_face};
use super::object::Face;
use super::real;
use super::text::measured;
use sake::win::Reply;
use sake::win::ole32::com::IID_IUNKNOWN;

/// 任意の仕事。
fn any_work() -> Work {
    match kani::any::<u8>() {
        0 => Work::Throw,
        1 => Work::Format,
        2 => Work::Params,
        3 => Work::Monitor,
        4 => Work::Design,
        5 => Work::Fallback,
        6 => Work::Private,
        7 => Work::Shaping,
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

/// レイアウトは、形式の版が形式の面、レイアウトの版が主な面、IUnknown が別の面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_layout_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&TEXT_FORMAT, wanted) {
        Some(Face::Format)
    } else if among(&TEXT_LAYOUT, wanted) {
        Some(Face::Main)
    } else {
        among(&[IID_IUNKNOWN], wanted).then_some(Face::Unknown)
    };
    assert_eq!(layout_face(wanted), expected);
}

/// 代わりの書体の決まりは、IUnknown が別の面で、二つの版が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_fallback_ids() {
    answers_only(&FONT_FALLBACK, Face::Unknown);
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

/// 集まり・書体・ファイルは IUnknown が主な面、読み手・文字列は自分だけの面で、自分のどの版も主な面。他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_single_ids() {
    let wanted: [u8; 16] = kani::any();
    let kinds: [(&[[u8; 16]], Face); 5] = [(&FONT_COLLECTION, Face::Main), (&FONT, Face::Main), (&FONT_FILE, Face::Main), (&FONT_FILE_LOADER, Face::Unknown), (&LOCALIZED_STRINGS, Face::Unknown)];
    for (ids, unknown) in kinds {
        let expected = if among(&[IID_IUNKNOWN], wanted) { Some(unknown) } else { among(ids, wanted).then_some(Face::Main) };
        assert_eq!(face_in(ids, unknown, wanted), expected);
    }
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
