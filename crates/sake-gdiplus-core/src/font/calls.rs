//! GDI+ の書体の族と、族の集まりの関数。
//!
//! 測った出力は guest/gdipfam.golden (このゲストが持つ書体) と guest/gdiplist.golden (機械の書体)。

use sake_gdiplus_rules::font::cells::Cells;
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{DataLength, Flags, GpCollection, GpFamily, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::font::family::Collection;
use crate::font::tables::{Listing, Tables};
use crate::objects::{Shelf, answer, give, give_nothing, held, refused};

#[cfg(test)]
mod tests;

/// GdipGetFamilyName の書く単位の最大 (NUL を除く)。
const LONGEST_NAME: usize = 31;
/// 族を探す名前として読む単位の最大。
const MOST_NAME: usize = 0x1_0000;
/// TRUE。
const TRUE: u32 = 1;

/// 族と集まりの関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// 族と集まりの表。
    pub tables: Tables<'a>,
    /// 機械の集まりが並べる書体の決め方。
    pub listing: Listing<'a>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 状態 `status` の答えで、`error` があれば最後のエラーをその値にする。
const fn told(status: Status, error: Option<WinError>) -> Answer {
    let mut told = answer(status);
    told.error = error;
    told
}

/// `value` を `out` へ書いて Ok。`error` があれば最後のエラーをその値にする。
fn tell(guest: &mut Guest<'_>, value: &[u8], out: Va, error: Option<WinError>) -> Result<Answer, Halt> {
    guest.write(out, value)?;
    Ok(told(Status::Ok, error))
}

/// 族の寸法についての答え `ask` を `out` へ書く。
fn tell_cells<const N: usize>(mut state: State<'_>, (family, out): (GpFamily, Va), ask: fn(Cells) -> [u8; N]) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    match state.tables.use_cells(family.0)? {
        Ok((cells, error)) => tell(&mut state.guest, &ask(cells), out, error),
        Err(status) => Ok(answer(status)),
    }
}

/// 共通の族 (サンセリフ・セリフ・等幅の番号から `which` が選ぶ) のポインタを `out` へ書く。
fn shared_family(mut state: State<'_>, out: Va, which: fn([usize; 3]) -> usize) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    let (_, error) = state.tables.installed_collection()?;
    let index = which(state.tables.machine().shared);
    let family = state.tables.machine_family(index)?;
    tell(&mut state.guest, &family.to_le_bytes(), out, error)
}

/// `GdipCloneFontFamily(族, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は族の借りを一つ増やし、同じポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn clone_family(mut state: State<'_>, (family, out): (GpFamily, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    match state.tables.borrow(family.0)? {
        Ok(()) => tell(&mut state.guest, &family.0.to_le_bytes(), out, None),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipCreateFontFamilyFromName(名前, 集まり, 出力先)`。
///
/// # 契約
/// - 拒む: 長すぎる名前か、測った一覧から決まらない名前なら `UnlistedFont`、知らないポインタは `UnknownObject`
/// - 後: 起きていなければ GdiplusNotInitialized、名前か出力先が NULL なら InvalidParameter で出力先に触れない。集まり (NULL なら機械の書体) に
///   どれかの言語の名前の同じ族があればポインタを書いて Ok、無ければ NULL を書いて FontFamilyNotFound @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests gdiplist::the_default_host_matches_windows)
pub fn create_family(mut state: State<'_>, (name, collection, out): (Va, GpCollection, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out, name]) {
        return Ok(answer(status));
    }
    let Some(name) = state.guest.wide_string(name, MOST_NAME)? else { return Err(Halt::Refused(GdiplusCase::UnlistedFont.into())) };
    let (collection, error) = match collection.0 {
        0 => state.tables.installed_collection()?,
        handle => (handle, None),
    };
    let Ok(searched) = held(state.tables.collections, collection)? else { return Ok(told(Status::InvalidParameter, error)) };
    let searched = searched.clone();
    let mut answered = match state.tables.find(&searched, &name)? {
        Some(family) => tell(&mut state.guest, &family.to_le_bytes(), out, None)?,
        None => give_nothing(&mut state.guest, Status::FontFamilyNotFound, out)?,
    };
    answered.error = error;
    Ok(answered)
}

/// `GdipDeleteFontFamily(族)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 族が NULL なら InvalidParameter、他は借りを一つ減らして Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn delete_family(mut state: State<'_>, (family,): (GpFamily,)) -> Result<Answer, Halt> {
    Ok(answer(match state.tables.give_back(family.0)? {
        Ok(()) => Status::Ok,
        Err(status) => status,
    }))
}

/// `GdipDeletePrivateFontCollection(集まりのポインタの番地)`。
///
/// # 契約
/// - 拒む: [`Tables::drop_collection`] の拒むもの、触れられなければ access violation
/// - 後: 番地が NULL なら InvalidParameter。他は、そこにある集まり (NULL ならどれも) を消し、NULL を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn delete_collection(mut state: State<'_>, (held_at,): (Va,)) -> Result<Answer, Halt> {
    if held_at.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let collection = u32::from_le_bytes(state.guest.read::<4>(held_at)?);
    state.tables.drop_collection(collection)?;
    give_nothing(&mut state.guest, Status::Ok, held_at)
}

/// `GdipGetCellAscent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない上の高さ (16 ビット) を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_cell_ascent(state: State<'_>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Answer, Halt> {
    tell_cells(state, (family, out), |cells| cells.ascent.to_le_bytes())
}

/// `GdipGetCellDescent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない下の深さ (16 ビット) を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_cell_descent(state: State<'_>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Answer, Halt> {
    tell_cells(state, (family, out), |cells| cells.descent.to_le_bytes())
}

/// `GdipGetEmHeight(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない em (16 ビット) を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_em_height(state: State<'_>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Answer, Halt> {
    tell_cells(state, (family, out), |cells| cells.em.to_le_bytes())
}

/// `GdipGetLineSpacing(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない行の高さ (16 ビット) を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_line_spacing(state: State<'_>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Answer, Halt> {
    tell_cells(state, (family, out), |cells| cells.line.to_le_bytes())
}

/// `GdipIsStyleAvailable(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 族か出力先が NULL なら InvalidParameter、他は、無い書式も作って描くので、いつも TRUE を書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn is_style_available(state: State<'_>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Answer, Halt> {
    tell_cells(state, (family, out), |_| TRUE.to_le_bytes())
}

/// `GdipGetFamilyName(族, 出力先, 言語)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、測っていない言語の名前なら `UnmeasuredNameLanguage`
/// - 後: 族が NULL なら InvalidParameter、出力先が NULL なら Ok。他は言語 (下の 16 ビット) の名前を 31 単位まで NUL 終わりで書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests gdiplist::the_default_host_matches_windows)
pub fn get_family_name(mut state: State<'_>, (family, out, language): (GpFamily, Va, LocaleNumber)) -> Result<Answer, Halt> {
    let family = match held(state.tables.families, family.0)? {
        Ok(family) => family,
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(answer(Status::Ok));
    }
    let [first, second, _, _] = language.0.to_le_bytes();
    let Some(name) = family.called(u16::from_le_bytes([first, second])) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredNameLanguage.into())) };
    let mut bytes = Vec::new();
    for unit in name.iter().take(LONGEST_NAME) {
        bytes.extend(unit.to_le_bytes());
    }
    bytes.extend([0; 2]);
    tell(&mut state.guest, &bytes, out, None)
}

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

/// `GdipGetGenericFontFamilyMonospace(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 出力先が NULL なら InvalidParameter、他は等幅の共通の族のポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_generic_monospace(state: State<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    shared_family(state, out, |[_, _, index]| index)
}

/// `GdipGetGenericFontFamilySansSerif(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 出力先が NULL なら InvalidParameter、他はサンセリフの共通の族のポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_generic_sans_serif(state: State<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    shared_family(state, out, |[index, _, _]| index)
}

/// `GdipGetGenericFontFamilySerif(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 出力先が NULL なら InvalidParameter、他はセリフの共通の族のポインタを書いて Ok @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub fn get_generic_serif(state: State<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    shared_family(state, out, |[_, index, _]| index)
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
