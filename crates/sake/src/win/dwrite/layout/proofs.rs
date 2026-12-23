//! 文字のレイアウトの、値を全て調べる証明。

use super::super::compose::{cluster_flags, is_backward, wrapping_of};
use super::super::grips::{Grip, gained};
use super::super::typeset::{is_bare, is_selector};
use super::compositions::made_of;
use super::breaks::{Class, joined, mandatory, unit};
use super::levels::{Side, side_of};
use super::scripts::{Script, parted};
use super::spans::{Extent, Spans};
use super::wrap::{Cluster, Role, Wrapping};

/// 任意の行分割の分類。
fn any_class() -> Class {
    match kani::any::<u8>() {
        0 => Class::Al,
        1 => Class::B2,
        2 => Class::Ba,
        3 => Class::Bb,
        4 => Class::Bk,
        5 => Class::Cb,
        6 => Class::Cl,
        7 => Class::Cm,
        8 => Class::Cp,
        9 => Class::Cr,
        10 => Class::Ex,
        11 => Class::Gl,
        12 => Class::Hy,
        13 => Class::Id,
        14 => Class::In,
        15 => Class::Is,
        16 => Class::Jl,
        17 => Class::Jt,
        18 => Class::Jv,
        19 => Class::Lf,
        20 => Class::Nl,
        21 => Class::Ns,
        22 => Class::Nu,
        23 => Class::Op,
        24 => Class::Po,
        25 => Class::Pr,
        26 => Class::Qu,
        27 => Class::Ri,
        28 => Class::Sp,
        29 => Class::Sy,
        30 => Class::Wj,
        _ => Class::Zw,
    }
}

/// 任意の分類は、改行の四つだけが必ず折り返し、結合しない分類は付かず、結合する文字は改行・空白・ZW の他の基底に付く。
#[kani::proof]
#[kani::unwind(2)]
fn dwrite_break_mandatory() {
    let (own, before) = (any_class(), any_class());
    assert_eq!(mandatory(own), own == Class::Bk || own == Class::Cr || own == Class::Lf || own == Class::Nl);
    let base = unit(before, None);
    assert!(!base.attached && base.class != Class::Cm);
    let next = unit(own, Some(base));
    let attached = own == Class::Cm && !mandatory(base.class) && base.class != Class::Sp && base.class != Class::Zw;
    assert_eq!(next.attached, attached);
    assert_eq!(next.class, if attached { base.class } else { unit(own, None).class });
    let around: Option<Class> = if kani::any() { Some(any_class()) } else { None };
    assert!(joined(own, Class::Wj, around) && joined(Class::Gl, own, around) && joined(own, Class::Cl, around));
    assert!(!joined(Class::Id, Class::Id, Some(Class::Id)) && !joined(Class::Ba, Class::Al, Some(Class::Ba)));
}

/// 範囲は、和が 32 ビットに収まるときだけ受ける。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_layout_extents() {
    let (first, length): (u32, u32) = (kani::any(), kani::any());
    let sum = u64::from(first) + u64::from(length);
    assert_eq!(Extent::new(first, length).is_some(), sum <= u64::from(u32::MAX));
}

/// 任意のまとまりと、その役目の番号。
fn any_cluster() -> (usize, Cluster) {
    let roles = [Role::Plain, Role::SoftHyphen, Role::Space, Role::Tab, Role::Return, Role::Newline];
    let index: usize = kani::any();
    kani::assume(index < roles.len());
    (index, Cluster { width: kani::any(), length: kani::any(), role: roles[index], wraps: kani::any() })
}

/// 空白の印は四つの役目だけ。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_line_roles() {
    let (index, cluster) = any_cluster();
    assert_eq!(cluster.is_white(), index >= 2);
}

/// まとまりの語は、長さと印を別のビットに持つ。改行とハイフンは同時に付かず、改行は空白でもある。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_cluster_flags() {
    let (index, cluster) = any_cluster();
    let turned: bool = kani::any();
    let words = cluster_flags(cluster, turned);
    assert_eq!(words & 0xFFFF, u32::from(cluster.length));
    assert_eq!(words >> 16 & 1 == 1, cluster.wraps);
    assert_eq!(words >> 17 & 1 == 1, cluster.is_white());
    assert_eq!(words >> 18 & 1 == 1, index == 5);
    assert_eq!(words >> 19 & 1 == 1, index == 1);
    assert_eq!(words >> 20, u32::from(turned));
}

/// 左から書く字は、右から書く文字でも、数字でも、字を描かない文字でもない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_levels_sides() {
    let (point, (_, cluster)): (u32, _) = (kani::any(), any_cluster());
    match side_of(point, cluster.role) {
        Some(Side::Letter) => assert!(!is_backward(point) && !is_bare(point) && !is_selector(point) && point >= 0x41),
        Some(Side::Digit) => assert!(point >= 0x30 && point <= 0x39),
        Some(Side::Blank) => assert!(cluster.role == Role::Space),
        Some(Side::Cut) => assert!(is_bare(point)),
        None => {}
    }
}

/// 切り詰めると、単語の中で折り返す方法は選ばれない。切り詰めは他の方法を変えない。右から読む文字に ASCII と漢字とかなは入らない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_layout_wrapping() {
    let value: u32 = kani::any();
    kani::assume(value < 5);
    assert_eq!(wrapping_of(value, true) == Wrapping::Word, value == 2);
    assert_eq!(wrapping_of(value, false) == Wrapping::Never, value == 1);
    assert!(value == 0 || wrapping_of(value, true) == wrapping_of(value, false));
    let point: u32 = kani::any();
    if is_backward(point) {
        assert!(point >= 0x590 && !(0x3000..0xFB00).contains(&point) && point < 0x2_0000);
    }
}

/// 字を描かない文字と異体字の選択は重ならず、どちらも空白 U+0020 を含まない。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_typeset_characters() {
    let point: u32 = kani::any();
    assert!(!(is_bare(point) && is_selector(point)));
    if is_selector(point) {
        assert!(point >= 0xFE00 && point <= 0xE_01EF);
    }
    if is_bare(point) {
        assert!(point != 0x20 && point <= 0x2029);
    }
}

/// 任意の二つずつの参照の並びで、得たものは、どの参照についても、後の数が前の数を超えた分だけある。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_layout_grips() {
    let grip = || if kani::any() { Grip::Collection(kani::any()) } else { Grip::Guest(kani::any()) };
    let (before, after) = ([grip(), grip()], [grip(), grip()]);
    let known = grip();
    let left = gained(&before, &after);
    let count = |grips: &[Grip]| grips.iter().filter(|grip| **grip == known).count();
    assert_eq!(count(&left), count(&after).saturating_sub(count(&before)));
}

/// 任意の範囲の値を一度変えた後、任意の位置の値は、範囲の中なら新しい値、外なら元の値で、答える範囲は位置を含む。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_layout_spans() {
    let (first, length, position): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (old, new): (u8, u8) = (kani::any(), kani::any());
    let Some(extent) = Extent::new(first, length) else { return };
    let mut spans = Spans::new(old);
    spans.change(extent, |value| *value = new);
    let span = spans.at(position);
    let inside = first <= position && position < first + length;
    assert_eq!(*span.value, if inside { new } else { old });
    assert!(span.first <= position && (position < span.end || position == u32::MAX));
}

/// 合成の表の引き方: 字と記号の順の組の中の、同じ組の合成した字だけを返す。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_compositions() {
    let rows: [(u16, u16, u16); 3] = kani::any();
    kani::assume((rows[0].0, rows[0].1) < (rows[1].0, rows[1].1) && (rows[1].0, rows[1].1) < (rows[2].0, rows[2].1));
    let bytes = rows.map(|(base, mark, made)| {
        let ([a, b], [c, d], [e, f]) = (base.to_le_bytes(), mark.to_le_bytes(), made.to_le_bytes());
        [a, b, c, d, e, f]
    });
    let (base, mark): (u32, u32) = (kani::any(), kani::any());
    let held = rows.iter().find(|row| u32::from(row.0) == base && u32::from(row.1) == mark);
    assert_eq!(made_of(&bytes, base, mark), held.map(|row| u32::from(row.2)));
}

/// 用字系の並びは、決まった用字系が違うときだけ分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_scripts_part() {
    let (run, own): (Option<u32>, Option<u32>) = (kani::any(), kani::any());
    assert_eq!(parted(run.map(Script), own.map(Script)), run.is_some() && own.is_some() && run != own);
}
