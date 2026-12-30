//! 族の集まりの数と並びと、集まりを作る関数。

use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{DataLength, GpCollection};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, tell};
use crate::cases::GdiplusCase;
use crate::font::family::Collection;
use crate::objects::{Shelf, answer, give, held, refused};

/// 出力先 `out` へ書く関数の、集まり `handle` の写し。
fn collection_for(state: &State<'_>, handle: u32, out: Va) -> Result<Result<Collection, Status>, Halt> {
    if out.get() == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    Ok(held(state.tables.collections, handle)?.cloned())
}

/// `GdipGetFontCollectionFamilyCount(集まり, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、数が 32 ビットを超えれば `ObjectsRunOut`
/// - 後: 集まりか出力先が NULL なら InvalidParameter、他は族の数を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests gdiplist::the_default_host_matches_windows)
pub fn get_family_count(mut state: State<'_>, (collection, out): (GpCollection, Va)) -> Result<Answer, Halt> {
    let collection = match collection_for(&state, collection.0, out)? {
        Ok(collection) => collection,
        Err(status) => return Ok(answer(status)),
    };
    let count = u32::try_from(state.tables.count(&collection, state.listing)).map_err(|_| Halt::Refused(GdiplusCase::ObjectsRunOut.into()))?;
    tell(&mut state.guest, &count.to_le_bytes(), out, None)
}

/// `GdipGetFontCollectionFamilyList(集まり, 求める数, 並び, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、触れられなければ access violation
/// - 後: 集まりか並びか出力先が NULL なら InvalidParameter。他は大文字にした名前の順の族のポインタを、求める数まで並びに書き、書いた数を出力先に書いて Ok。求める数が負なら 0 個 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 並びを書いた後で止まる
pub fn get_family_list(mut state: State<'_>, (collection, sought, list, found): (GpCollection, DataLength, Va, Va)) -> Result<Answer, Halt> {
    if list.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let collection = match collection_for(&state, collection.0, found)? {
        Ok(collection) => collection,
        Err(status) => return Ok(answer(status)),
    };
    let mut families = state.tables.listed(&collection, state.listing)?;
    families.truncate(usize::try_from(sought.0.cast_signed().max(0)).map_err(|_| Halt::Refused(GdiplusCase::ObjectsRunOut.into()))?);
    let bytes: Vec<u8> = families.iter().flat_map(|family| family.to_le_bytes()).collect();
    state.guest.write(list, &bytes)?;
    let count = u32::try_from(families.len()).map_err(|_| Halt::Refused(GdiplusCase::ObjectsRunOut.into()))?;
    tell(&mut state.guest, &count.to_le_bytes(), found, None)
}

/// `GdipNewInstalledFontCollection(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 出力先が NULL なら InvalidParameter、他は機械の書体の集まりの、いつも同じポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn new_installed_collection(mut state: State<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    let (handle, error) = state.tables.installed_collection()?;
    tell(&mut state.guest, &handle.to_le_bytes(), out, error)
}

/// `GdipNewPrivateFontCollection(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。他は族の無い集まりのポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn new_private_collection(mut state: State<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    match refused(state.running, &[out]) {
        Some(status) => Ok(answer(status)),
        None => give(Shelf { made: state.tables.made, table: state.tables.collections }, &mut state.guest, Collection::default(), out),
    }
}
