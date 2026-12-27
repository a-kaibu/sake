//! 範囲の初めを覆う書体の探し方。

use super::super::cases::DwriteCase;
use super::super::collection::usual_families;
use super::super::fallback::{Bond, Halt, Link, Tongue, Walk, tongue};
use super::super::fonts::{FamilyRow, Look, family_named};
use sake_dwrite_core::tags::lower;
use sake_dwrite_core::locales::tagged;
use super::super::matching::Shape;
use super::super::Dwrite;
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use super::{API, Spoken, machine, holds, look_with, stands, stand_with};

/// 文字を割り当てる頼み。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wish<'a> {
    /// 工場。
    pub(crate) factory: u32,
    /// もとの家族。
    pub(crate) base: Option<&'static FamilyRow>,
    /// 頼まれた形。
    pub(crate) wanted: Shape,
    /// 言語と、それが続く長さ (分かっていなければ `None`)。
    pub(crate) tongue: Option<Spoken>,
    /// 範囲の長さ。
    pub(crate) length: usize,
    /// 尋ねた順の、文字列の答え。
    pub(crate) answers: &'a [Vec<u16>],
}

/// 範囲の初めを覆うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cover {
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
pub(crate) fn covering(ctx: &Ctx<'_, '_, Dwrite>, wish: Wish<'_>) -> Result<Option<(usize, Cover)>, Halt> {
    let mut walk = Walk::new(wish.answers, wish.length)?;
    let tables = machine(ctx.core().code_page);
    let links = tables.language(Tongue::Other);
    let Some(first) = walk.at(0)? else { return Ok(None) };
    let (point, _) = first;
    let mut limit = wish.length;
    if let Some(row) = wish.base {
        if let Some(look) = look_with(ctx, row, wish.wanted, point)? {
            let to = walk.run(first, wish.length, |before, now| match links.link(before, now) {
                Link::Free => Ok(look_with(ctx, row, wish.wanted, now)? == Some(look)),
                Link::Held => holds(ctx, look, now)?.ok_or(unsupported(API, DwriteCase::AbsentFontFile)),
                Link::Kept => Ok(true),
            })?;
            return Ok(Some((to, Cover::Base(row, look))));
        }
        limit = walk.ahead(|walk| walk.run(first, wish.length, |before, now| Ok(links.link(before, now) != Link::Free || look_with(ctx, row, wish.wanted, now)?.is_none())))?;
    }
    let Spoken { tongue, reach } = wish.tongue.ok_or(Halt::Locale)?;
    let language = tables.language(tongue);
    let opening = language.opening(point);
    let to = walk.ahead(|walk| walk.reach(first, limit.min(reach), |before, now| language.follows(opening, before, now)))?;
    let Some(stand) = opening.stand.and_then(|stand| tables.stands.get(stand)) else { return Ok(Some((to, Cover::Nothing(point)))) };
    let rows = usual_families(ctx, API, wish.factory)?;
    let name: Vec<u16> = stand.name.encode_utf16().collect();
    let row = family_named(rows, &name).and_then(|index| rows.get(index)).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
    let look = stand_with(stand, row, wish.wanted, point).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
    let to = walk.run(first, to, |before, now| {
        Ok(match links.link(before, now) {
            Link::Free => stand_with(stand, row, wish.wanted, now) == Some(look),
            Link::Held => language.group(now).is_some_and(|(_, group)| group.bond != Bond::Own || group.stand.is_some()) && stands(stand, row, look.row, now),
            Link::Kept => true,
        })
    })?;
    Ok(Some((to, Cover::Stand(row, look))))
}

/// 地域の名前 `name` の言語。空の名前は利用者の地域で、機械ごとに決まる。
///
/// # 契約
/// - 拒む: 形の違う名前なら `None`
/// - 後: 英字を小文字にした名前の [`tongue`] @test(sake::guests dwfall::the_default_host_matches_windows)
pub(crate) fn tongue_of(page: CodePage, mut name: Vec<u16>) -> Option<Tongue> {
    if name.is_empty() {
        return Some(match page {
            CodePage::Western => Tongue::Other,
            CodePage::Japanese => Tongue::Japanese,
        });
    }
    if !tagged(&name) {
        return None;
    }
    for unit in &mut name {
        *unit = lower(*unit);
    }
    Some(tongue(&name))
}
