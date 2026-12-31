//! 文字列を文字のまとまり (IDWriteTextLayout::GetClusterMetrics の一つ) に分ける規則。書体の文字の並びは関わらない。
//!
//! 結合する文字は基底の文字と一つのまとまりになり、後ろで折り返せるかはまとまりの最後の文字が決める ([`super::breaks`])。

use sake_num::{Absent, OrAbsent as _};

use super::units::character;
use super::breaks::{After, Class, breaks, class_of, mandatory, unit};
use super::scripts::{parted, script_of};
use super::wrap::Role;

/// ZERO WIDTH JOINER。折り返しの分類は GL だが、まとまりには結合する文字と同じに入る。
const JOINER: u32 = 0x200D;

/// ZERO WIDTH NON-JOINER。結合する文字だが、まとまりは前と分かれ、幅が無い (guest/dwblank.golden)。
pub const NON_JOINER: u32 = 0x200C;

/// 一つのまとまり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grain {
    /// 文字 (初めが基底)。
    pub points: Vec<u32>,
    /// 単位の数。
    pub length: u16,
    /// 行分けでの役割。
    pub role: Role,
    /// 後ろで折り返せるか。
    pub wraps: bool,
    /// 改行までの文字の中に、用字系の決まった文字が在るか。
    pub settled: bool,
}

/// 分類 `class` の文字 `point` の、行分けでの役割。`next` は次の文字の分類。
///
/// # 契約
/// - 後: LF の前の CR は [`Role::Return`]、他の改行は [`Role::Newline`]。タブ・soft hyphen・空白はその役割、他は [`Role::Plain`] @test(grains_join_marks_to_their_base) @test(sake::guests dwlines::the_default_host_matches_windows)
fn role(point: u32, class: Class, next: Option<Class>) -> Role {
    if class == Class::Cr && next == Some(Class::Lf) {
        return Role::Return;
    }
    if mandatory(class) {
        return Role::Newline;
    }
    match point {
        0x09 => Role::Tab,
        0xAD => Role::SoftHyphen,
        0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000 => Role::Space,
        _ => Role::Plain,
    }
}

/// まとまり `grains` の `first` 番目からを、用字系の決まり方 `settled` にする。
///
/// # 契約
/// - 後: `first` 番目からの [`Grain::settled`] だけが変わる @test(a_paragraph_settles_its_script)
#[flux_rs::spec(fn(&mut [Grain], usize, bool))]
fn settle(grains: &mut [Grain], first: usize, settled: bool) {
    for grain in grains.iter_mut().skip(first) {
        grain.settled = settled;
    }
}

/// 書体の並びが単位の位置 `parts` で替わる文字列 `text` のまとまり。
///
/// 結合する文字も、基底と書体か用字系が違えば一つのまとまりになる (docs/measured/dwrite.md。折り返しの分類は基底に付いたまま)。
///
/// # 契約
/// - 後: 長さの和が文字列の長さの、初めからの順のまとまり。`parts` の位置を跨ぐまとまりは無い @test(grains_join_marks_to_their_base) @test(sake::guests dwlines::the_default_host_matches_windows)
#[must_use]
pub fn grains(text: &[u16], parts: &[usize]) -> Vec<Grain> {
    let mut points = Vec::new();
    let mut rest = text;
    while let Some((point, width)) = character(rest) {
        points.push((point, width));
        rest = rest.get(width..).absent_default(Absent::PastEnd);
    }
    let classes: Vec<Class> = points.iter().map(|(point, _)| class_of(*point)).collect();
    let mut grains: Vec<Grain> = Vec::new();
    let (mut before, mut at) = (None, 0_usize);
    let mut following = classes.iter().skip(1);
    let (mut script, mut opened) = (None, 0_usize);
    for (((point, width), class), after) in points.into_iter().zip(&classes).zip(breaks(&classes)) {
        let now = unit(*class, before);
        let marks = now.attached && point != NON_JOINER || (point == JOINER && unit(Class::Cm, before).attached);
        let own = script_of(point);
        let bound = marks && parts.binary_search(&at).is_err() && !parted(script, own);
        script = own.or(script);
        at = at.saturating_add(width);
        before = Some(now);
        let (length, wraps) = (if width == 2 { 2 } else { 1 }, after != After::May);
        let next = following.next().copied();
        match grains.last_mut() {
            Some(base) if bound => {
                base.points.push(point);
                base.length = base.length.saturating_add(length);
                base.wraps = wraps;
            }
            Some(_) | None => grains.push(Grain { points: vec![point], length, role: role(point, *class, next), wraps, settled: false }),
        }
        if mandatory(*class) && !(*class == Class::Cr && next == Some(Class::Lf)) {
            settle(&mut grains, opened, script.is_some());
            (script, opened) = (None, grains.len());
        }
    }
    settle(&mut grains, opened, script.is_some());
    grains
}

#[cfg(test)]
mod tests;
