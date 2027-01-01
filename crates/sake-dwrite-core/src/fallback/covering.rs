//! 範囲の初めを覆う書体の探し方。

use sake_font::sysface::FontFile;
use sake_save::Save;
use sake_winapi::step;

use super::{Bond, Fallbacks, First, Halt, Link, Neighbors, Stand, Tongue, Walk, tongue};
use crate::cases::DwriteCase;
use crate::faces::calls::{broken, machine_face};
use crate::coverage::measured;
use crate::fonts::{FamilyRow, FontRow, Look, family_named};
use crate::fonts::matched::{first_held, first_of};
use crate::groups::within;
use crate::locales::tagged;
use crate::matching::{Shape, Undecided};
use crate::tags::lower;

/// 地域の答えの言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Spoken {
    /// 言語。
    pub tongue: Tongue,
    /// 続く長さ。
    pub reach: usize,
}

/// 書体を探すのに使う、機械の表。
#[derive(Clone, Copy)]
pub struct Lookup<'a> {
    /// 代わりの書体の表。
    pub tables: &'static Fallbacks,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 代わりの家族を引く、工場のいつもの集まりの家族。
    pub rows: &'static [FamilyRow],
}

fn refused(case: DwriteCase) -> step::Halt {
    step::Halt::Refused(case.into())
}

/// 文字を割り当てる頼み。
#[derive(Clone, Copy, Debug)]
pub struct Wish<'a> {
    /// もとの家族。
    pub base: Option<&'static FamilyRow>,
    /// 頼まれた形。
    pub wanted: Shape,
    /// 言語と、それが続く長さ (分かっていなければ `None`)。
    pub tongue: Option<Spoken>,
    /// 範囲の長さ。
    pub length: usize,
    /// 尋ねた順の、文字列の答え。
    pub answers: &'a [Vec<u16>],
}

/// 範囲の初めを覆うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// もとの家族の書体。
    Base(&'static FamilyRow, Look),
    /// 代わりの家族の書体。
    Stand(&'static FamilyRow, Look),
    /// 書体が無い (初めの文字)。
    Nothing(u32),
}

/// 範囲の初めを覆うものと、覆う単位の数。
///
/// # 契約
/// - 拒む: 答えか言語が足りなければ、次に尋ねるもの。機械に無いか読めないもとの書体のファイル、集まりに無い代わりの家族なら `End`
/// - 後: 規則は [`super::fallback`]。空の範囲なら `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
pub fn covering(lookup: Lookup<'_>, wish: Wish<'_>) -> Result<Option<(usize, Cover)>, Halt> {
    let mut walk = Walk::new(wish.answers, wish.length)?;
    let Lookup { tables, files, rows } = lookup;
    let links = tables.language(Tongue::Other);
    let Some((point, width)) = walk.at(0)? else { return Ok(None) };
    let first = First { point, width };
    let mut limit = wish.length;
    if let Some(row) = wish.base {
        if let Some(look) = look_with(files, row, wish.wanted, point)? {
            let to = walk.run(first, wish.length, |before, now| match links.link(Neighbors { before, now }) {
                Link::Free => Ok(look_with(files, row, wish.wanted, now)? == Some(look)),
                Link::Held => holds(files, look, now)?.ok_or_else(|| refused(DwriteCase::AbsentFontFile)),
                Link::Kept => Ok(true),
            })?;
            return Ok(Some((to, Cover::Base(row, look))));
        }
        limit = walk.ahead(|walk| walk.run(first, wish.length, |before, now| Ok(links.link(Neighbors { before, now }) != Link::Free || look_with(files, row, wish.wanted, now)?.is_none())))?;
    }
    let Spoken { tongue, reach } = wish.tongue.ok_or(Halt::Locale)?;
    let language = tables.language(tongue);
    let opening = language.opening(point);
    let to = walk.ahead(|walk| walk.reach(first, limit.min(reach), |before, now| language.follows(opening, Neighbors { before, now })))?;
    let Some(stand) = opening.stand.and_then(|stand| tables.stands.get(stand)) else { return Ok(Some((to, Cover::Nothing(point)))) };
    let name: Vec<u16> = stand.name.encode_utf16().collect();
    let row = family_named(rows, &name).and_then(|index| rows.get(index)).ok_or_else(|| refused(DwriteCase::EmptyFamily))?;
    let look = stand_with(stand, row, wish.wanted, point).ok_or_else(|| refused(DwriteCase::EmptyFamily))?;
    let to = walk.run(first, to, |before, now| {
        Ok(match links.link(Neighbors { before, now }) {
            Link::Free => stand_with(stand, row, wish.wanted, now) == Some(look),
            Link::Held => language.group(now).is_some_and(|(_, group)| group.bond != Bond::Own || group.stand.is_some()) && stands(stand, row, look.row, now),
            Link::Kept => true,
        })
    })?;
    Ok(Some((to, Cover::Stand(row, look))))
}

/// 書体 `look` が `point` を持つか。機械に無い書体のファイルは測った表で答え、表にも無ければ分からない (`None`)。
///
/// # 契約
/// - 拒む: 読めない書体のファイル
/// - 後: 文字のグリフが 0 でなければ真 @test(sake::guests dwfall::the_default_host_matches_windows)
fn holds(files: &[FontFile], look: Look, point: u32) -> Result<Option<bool>, step::Halt> {
    let Some((file, face)) = machine_face(files, look) else { return Ok(measured(look, point)) };
    Ok(Some(file.glyph(face, point).ok_or_else(broken)? != 0))
}

/// 家族 `row` の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 読めない書体のファイルと、機械に無いファイルの中身で答えが変わるなら `End`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
fn look_with(files: &[FontFile], row: &'static FamilyRow, wanted: Shape, point: u32) -> Result<Option<Look>, step::Halt> {
    let mut fonts = Vec::new();
    for font in row.real {
        fonts.push((*font, holds(files, Look { row: font, added: 0 }, point)?));
    }
    first_held(row, &fonts, wanted).map_err(|Undecided| refused(DwriteCase::AbsentFontFile))
}

/// 代わりの家族 `stand` (集まりの行は `row`) の書体 `font` が、組の文字 `point` を持つか。
///
/// # 契約
/// - 後: 測った、無い文字の範囲の外なら真 @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
fn stands(stand: &Stand, row: &FamilyRow, font: &FontRow, point: u32) -> bool {
    for lack in stand.lacks {
        if row.fonts.iter().zip(0_u32..).any(|(known, number)| number == lack.font && **known == *font) {
            return !within(lack.edges.as_chunks().0, point);
        }
    }
    true
}

/// 代わりの家族 `stand` (集まりの行は `row`) の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 持つ書体が無ければ `None`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
fn stand_with(stand: &Stand, row: &'static FamilyRow, wanted: Shape, point: u32) -> Option<Look> {
    let mut fonts = Vec::new();
    for font in row.real {
        if stands(stand, row, font, point) {
            fonts.push(*font);
        }
    }
    first_of(row, &fonts, wanted)
}

/// 地域の名前 `name` の言語。空の名前は利用者の地域 `user`。
///
/// # 契約
/// - 拒む: 形の違う名前なら `None`
/// - 後: 英字を小文字にした名前の [`tongue`] @test(tests::an_empty_locale_is_the_user_s) @test(sake::guests dwfall::the_default_host_matches_windows)
#[must_use]
pub fn tongue_of(user: Tongue, mut name: Vec<u16>) -> Option<Tongue> {
    if name.is_empty() {
        return Some(user);
    }
    if !tagged(&name) {
        return None;
    }
    for unit in &mut name {
        *unit = lower(*unit);
    }
    Some(tongue(&name))
}

#[cfg(test)]
mod tests;
