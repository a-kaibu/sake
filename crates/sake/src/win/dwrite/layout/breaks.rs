//! 行の折り返しの機会 (DWRITE_BREAK_CONDITION) を決める規則。
//!
//! Unicode の行分割の分類 (UAX #14 の LineBreak.txt の値) から決まる。Windows 実機 (guest/dwlines.golden の全ての文字列と、全ての文字を
//! 挟んだ表 docs/measured/dwrite.md) に一致する規則:
//! - 結合する文字 (CM) は基底の文字に付き、基底と同じ分類になる。付く相手が無ければ AL。
//! - 改行の後は必ず折り返す。空白と ZW の前では折り返さない。
//! - 他は [`joined`] の並びの順の規則で折り返さず、どれにも当たらなければ折り返せる。

use Class::{Al, B2, Ba, Bb, Bk, Cb, Cl, Cm, Cp, Cr, Ex, Gl, Hy, Id, In, Is, Jl, Jt, Jv, Lf, Nl, Ns, Nu, Op, Po, Pr, Qu, Ri, Sp, Sy, Wj, Zw};

/// 行分割の分類。同じ扱いの分類はビルドでまとめる (build/linebreak.rs)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) enum Class {
    /// 普通の文字。
    Al,
    /// 前後の両方で折り返せるダッシュ。
    B2,
    /// 後ろで折り返せる文字。
    Ba,
    /// 前で折り返せる文字。
    Bb,
    /// 改行 (必ず折り返す)。
    Bk,
    /// 物。
    Cb,
    /// 閉じる約物。
    Cl,
    /// 結合する文字。
    Cm,
    /// 閉じる丸括弧。
    Cp,
    /// 復帰。
    Cr,
    /// 感嘆符と疑問符。
    Ex,
    /// 前後をつなぐ文字。
    Gl,
    /// ハイフン。
    Hy,
    /// 表意文字。
    Id,
    /// 離せない約物。
    In,
    /// 数の区切り。
    Is,
    /// ハングルの初めの字母。
    Jl,
    /// ハングルの終わりの字母。
    Jt,
    /// ハングルの中の字母。
    Jv,
    /// 改行 (LF)。
    Lf,
    /// 次の行 (NEL)。
    Nl,
    /// 行の頭に来ない文字。
    Ns,
    /// 数字。
    Nu,
    /// 開く約物。
    Op,
    /// 数の後ろの記号。
    Po,
    /// 数の前の記号。
    Pr,
    /// 引用符。
    Qu,
    /// 地域の印。
    Ri,
    /// 空白。
    Sp,
    /// 斜線。
    Sy,
    /// 単語をつなぐ文字。
    Wj,
    /// 幅の無い空白。
    Zw,
}

/// 文字の後ろの折り返し (DWRITE_BREAK_CONDITION のうち、並びの中で決まる三つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) enum After {
    /// 折り返せる。
    Can,
    /// 折り返さない。
    May,
    /// 必ず折り返す。
    Must,
}

/// 並びの中の一つの文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) struct Unit {
    /// もとの分類。
    pub(in crate::win::dwrite) own: Class,
    /// 結合する文字を基底と同じに、ハングルの字母を表意文字にした分類。
    pub(in crate::win::dwrite) class: Class,
    /// 基底に付いた結合する文字か。
    pub(in crate::win::dwrite) attached: bool,
}

/// 改行の分類か。
///
/// # 契約
/// - 後: BK・CR・LF・NL なら真 @kani(dwrite_break_mandatory)
#[flux_rs::spec(fn(Class) -> bool)]
pub(in crate::win::dwrite) const fn mandatory(class: Class) -> bool {
    matches!(class, Bk | Cr | Lf | Nl)
}

/// 結合する文字 `own` を、前の文字 `before` に付けた単位。
///
/// # 契約
/// - 後: 結合しない分類はそのまま (ハングルの字母は表意文字)。結合する文字は、改行・空白・ZW でない前の文字に付いて同じ分類になり、付く相手が無ければ AL @kani(dwrite_break_mandatory)
#[flux_rs::spec(fn(Class, Option<Unit>) -> Unit)]
pub(in crate::win::dwrite) fn unit(own: Class, before: Option<Unit>) -> Unit {
    if own != Cm {
        return Unit { own, class: if matches!(own, Jl | Jv | Jt) { Id } else { own }, attached: false };
    }
    match before {
        Some(base) if !mandatory(base.class) && !matches!(base.class, Sp | Zw) => Unit { own, class: base.class, attached: true },
        Some(_) | None => Unit { own, class: Al, attached: false },
    }
}

/// 空白を挟まずに隣り合う分類 `a` と `b` の間で折り返さないか。`base` は `a` から空白を遡った分類 (無ければ `None`)。
///
/// # 契約
/// - 後: 規則の順に当たる組なら真。物の前後は、引用符と閉じる約物の規則に当たらなければ折り返せる @kani(dwrite_break_mandatory) @test(sake::guests dwlines::the_default_host_matches_windows)
#[flux_rs::spec(fn(Class, Class, Option<Class>) -> bool)]
pub(in crate::win::dwrite) const fn joined(a: Class, b: Class, base: Option<Class>) -> bool {
    if matches!(a, Wj) || matches!(b, Wj) || matches!(a, Gl) || (matches!(b, Gl) && !matches!(a, Sp | Ba | Hy)) || matches!(b, Cl | Cp | Ex | Is | Sy) {
        return true;
    }
    if matches!((base, b), (Some(Op), _) | (Some(Qu), Op) | (Some(Cl | Cp), Ns) | (Some(B2), B2)) {
        return true;
    }
    if matches!(a, Sp) {
        return false;
    }
    if matches!(a, Qu) || matches!(b, Qu) {
        return true;
    }
    if matches!(a, Cb) || matches!(b, Cb) {
        return false;
    }
    matches!(
        (a, b),
        (_, Ba | Hy | Ns)
            | (Bb, _)
            | (Al | Id | In | Nu, In)
            | (Al | Po, Nu | Al | Op)
            | (Nu, Al | Po | Pr | Nu | Op)
            | (Pr, Id | Al | Op | Nu)
            | (Id, Po)
            | (Cl | Cp, Po | Pr)
            | (Cp | Is, Al | Nu)
            | (Hy | Sy, Nu)
    )
}

/// 前の並び `before` (空でない) の後ろの、`next` との間の折り返し。
///
/// # 契約
/// - 後: 改行の後は必ず (CR と LF の間は折り返さない)。結合した文字・改行・空白・ZW の前は折り返さない。ZW と空白の後は折り返せる。他は [`joined`] か、ハングルの字母の並びか、組にならない地域の印の後なら折り返さない @test(breaks_follow_the_measured_lines) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 分類はどの並びでも (場合を分けるだけ)
#[flux_rs::spec(fn(&[Unit], Unit) -> After)]
fn between(before: &[Unit], next: Unit) -> After {
    let Some(last) = before.last().copied() else { return After::May };
    if mandatory(last.class) {
        return if last.class == Cr && next.class == Lf { After::May } else { After::Must };
    }
    if next.attached || mandatory(next.class) || matches!(next.class, Sp | Zw) {
        return After::May;
    }
    let base = before.iter().rev().map(|unit| unit.class).find(|class| *class != Sp);
    if base == Some(Zw) {
        return After::Can;
    }
    let jamo = matches!((last.own, next.own), (Jl, Jv) | (Jv, Jt));
    let flags = before.iter().rev().take_while(|unit| unit.class == Ri).count();
    if joined(last.class, next.class, base) || jamo || (next.class == Ri && flags % 2 == 1) { After::May } else { After::Can }
}

/// 分類の並び `classes` の、文字ごとの後ろの折り返し。
///
/// # 契約
/// - 後: 隣り合う文字の間は [`between`]。終わりは改行なら必ず、他は折り返せる @test(breaks_follow_the_measured_lines) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 分類はどの並びでも (場合を分けるだけ)
#[flux_rs::spec(fn(&[Class]) -> Vec<After>)]
pub(super) fn breaks(classes: &[Class]) -> Vec<After> {
    let mut units: Vec<Unit> = Vec::new();
    let mut after = Vec::new();
    for class in classes {
        let next = unit(*class, units.last().copied());
        if !units.is_empty() {
            after.push(between(&units, next));
        }
        units.push(next);
    }
    if let Some(last) = units.last() {
        after.push(if mandatory(last.class) { After::Must } else { After::Can });
    }
    after
}

include!(concat!(env!("OUT_DIR"), "/linebreak_table.rs"));

/// 文字 `point` の行分割の分類。
///
/// # 契約
/// - 後: 表の範囲の分類。無ければ AL @test(classes_come_from_the_table) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Class)]
pub(super) fn class_of(point: u32) -> Class {
    let after = CLASSES.partition_point(|(_, last, _)| *last < point);
    match CLASSES.get(after) {
        Some((first, _, class)) if *first <= point => *class,
        Some(_) | None => Al,
    }
}
