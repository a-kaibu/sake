//! 書体の名前の読み方。

use super::*;

/// TTC の見出しの印。
const TTC_TAG: u32 = u32::from_be_bytes(*b"ttcf");

/// 面の目録の位置: TTC なら見出しの表の位置、TrueType なら 0 だけ。
///
/// # 契約
/// - 拒む: TTC の見出しを読めなければ `None`
/// - 後: TTC は numFonts の目録の位置、他は `[0]` @test(the_collection_faces_are_named_in_every_language)
pub(super) fn directories(bytes: &[u8]) -> Option<Vec<usize>> {
    let r = Reader { bytes };
    if r.u32(0)? != TTC_TAG {
        return Some(vec![0]);
    }
    let count = usize::try_from(r.u32(8)?).ok()?;
    let mut dirs = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(4)?.checked_add(12)?;
        dirs.push(usize::try_from(r.u32(at)?).ok()?);
    }
    Some(dirs)
}

/// 名前表の (3, 1) の、番号が `wanted` の範囲の綴り。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: 名前表の順の、範囲の番号の (言語・番号・綴り) @test(the_collection_faces_are_named_in_every_language)
#[must_use]
pub fn spellings(name: Reader<'_>, wanted: RangeInclusive<u16>) -> Option<Vec<Spelling>> {
    let count = usize::from(name.u16(2)?);
    let storage = usize::from(name.u16(4)?);
    let mut found = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(12)?.checked_add(6)?;
        let (platform, encoding, id) = (name.u16(at)?, name.u16(at.checked_add(2)?)?, name.u16(at.checked_add(6)?)?);
        if (platform, encoding) != (3, 1) || !wanted.contains(&id) {
            continue;
        }
        let language = name.u16(at.checked_add(4)?)?;
        let length = usize::from(name.u16(at.checked_add(8)?)?);
        let base = storage.checked_add(usize::from(name.u16(at.checked_add(10)?)?))?;
        let mut units = Vec::new();
        for k in 0..length.checked_div(2)? {
            units.push(name.u16(base.checked_add(k.checked_mul(2)?)?)?);
        }
        found.push(Spelling { language, id, units });
    }
    Some(found)
}

/// 名前表の名前 1 の (3, 1) の綴り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Families {
    /// 全ての言語の綴り (名前表の順、重なりは一つ)。
    pub every: Vec<Vec<u16>>,
    /// 英語 (0x409)。無ければ空。
    pub english: Vec<u16>,
    /// 日本語 (0x411)。無ければ英語と同じ。
    pub japanese: Vec<u16>,
}

/// 名前表の名前 1 の (3, 1) の綴り: 全ての言語と英語 (0x409) と日本語 (0x411)。
///
/// # 契約
/// - 拒む: レコードか綴りを読めなければ `None`
/// - 後: 全ての言語の綴りを名前表の順に重なりを除いたものと、最後の英語と日本語の綴り @test(the_collection_faces_are_named_in_every_language)
#[must_use]
pub fn family_names(name: Reader<'_>) -> Option<Families> {
    let mut every: Vec<Vec<u16>> = Vec::new();
    let mut english = Vec::new();
    let mut japanese = None;
    let read = spellings(name, 1..=1)?;
    for Spelling { language, id: _, units } in read {
        if language == 0x409 {
            english.clone_from(&units);
        }
        if language == 0x411 {
            japanese = Some(units.clone());
        }
        if !every.contains(&units) {
            every.push(units);
        }
    }
    let japanese = japanese.absent_with(Absent::Omitted, || english.clone());
    Some(Families { every, english, japanese })
}
