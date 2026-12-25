//! 文字の分割と行分けの、値を全て調べる証明。

use super::breaks::{Class, joined, mandatory, unit};
use super::compositions::made_of;
use super::scripts::{Script, parted};
use super::wrap::{Cluster, Role};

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

/// 任意のまとまりと、その役目の番号。
pub fn any_cluster() -> (usize, Cluster) {
    let roles = [Role::Plain, Role::SoftHyphen, Role::Space, Role::Tab, Role::Return, Role::Newline];
    let index: usize = kani::any();
    kani::assume(index < roles.len());
    (index, Cluster { width: kani::any(), length: kani::any(), role: roles[index], wraps: kani::any(), forced: kani::any() })
}

/// 空白の印は四つの役目だけ。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_line_roles() {
    let (index, cluster) = any_cluster();
    assert_eq!(cluster.is_white(), index >= 2);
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
