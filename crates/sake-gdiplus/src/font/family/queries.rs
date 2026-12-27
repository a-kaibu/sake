//! 書体の家族を尋ねる関数。

use super::*;

/// 集まり `collection` から名前 `name` の族を探し、借りを一つ増やす。
///
/// # 契約
/// - 拒む: [`machine_family`] の拒むもの、測った一覧から決まらない名前なら `UnlistedFont` の `End`
/// - 後: 族のポインタ。無ければ `None` @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 族のポインタを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Collection, &[u16]) -> Result<Option<u32>, End>)]
pub(crate) fn find_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: &Collection, name: &[u16]) -> Result<Option<u32>, End> {
    if let Some(handle) = given_named(ctx, collection, name) {
        return Ok(borrow_family(ctx, api, handle)?.ok().map(|()| handle));
    }
    if !collection.installed {
        return Ok(None);
    }
    match machine_of(ctx).find(name) {
        Found::Family(index) => machine_family(ctx, api, index).map(Some),
        Found::Absent => Ok(None),
        Found::Unlisted => Err(unsupported(api, GdiplusCase::UnlistedFont)),
    }
}

/// 族 `handle` の借りを一つ増やす。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの、借りの数があふれれば `ObjectsRunOut` の `End`
/// - 後: NULL なら InvalidParameter。渡した書体の族の借りは一つ増え、機械の族は変わらない @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(), Status>, End>)]
pub(crate) fn borrow_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(), Status>, End> {
    match objects::held_mut::<Family>(ctx, api, handle)? {
        Ok(Family::Given(given)) => given.holds = given.holds.checked_add(1).ok_or(unsupported(api, GdiplusCase::ObjectsRunOut))?,
        Ok(Family::Machine(_)) => {}
        Err(status) => return Ok(Err(status)),
    }
    Ok(Ok(()))
}

/// 族 `handle` の借りを一つ減らす。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: NULL なら InvalidParameter。渡した書体の族の借りは一つ減り、0 になれば族は無い。機械の族は変わらない @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`objects::discard_object`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(), Status>, End>)]
pub(crate) fn return_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(), Status>, End> {
    let last = match objects::held_mut::<Family>(ctx, api, handle)? {
        Ok(Family::Given(given)) => {
            given.holds = given.holds.saturating_sub(1);
            given.holds == 0
        }
        Ok(Family::Machine(_)) => false,
        Err(status) => return Ok(Err(status)),
    };
    if last {
        objects::discard_object::<Family>(ctx, api, handle)?;
    }
    Ok(Ok(()))
}

/// 族 `handle` の寸法を使う。ファイルから加えた族を初めて使うなら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は族の寸法 @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<Cells, Status>, End>)]
pub(crate) fn use_cells(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<Cells, Status>, End> {
    let (cells, first) = match objects::held_mut::<Family>(ctx, api, handle)? {
        Ok(Family::Given(given)) => (given.cells, std::mem::replace(&mut given.unread, false)),
        Ok(Family::Machine(listed)) => (listed.cells, false),
        Err(status) => return Ok(Err(status)),
    };
    if first {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Ok(cells))
}

/// 族 `handle` の書体のファイルと面。
///
/// # 契約
/// - 拒む: 族が無ければ `UnknownObject`、面を読み込んでいない機械の族なら `UnloadedFace` の `End`
/// - 後: 渡した書体の族は加えた面、機械の族は機械の書体のファイルの同じ英語の名前の面 @test(sake::guests gdipmeas::the_default_host_matches_windows)
pub(crate) fn face_in<'a>(ctx: &'a Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<(&'a FontFile, &'a Face), End> {
    let found = match ctx.dll().objects.family(handle).ok_or(unsupported(api, GdiplusCase::UnknownObject))? {
        Family::Given(Given { font, index, .. }) => font.faces.get(*index).map(|face| (&**font, face)),
        Family::Machine(listed) => needs::system_face(ctx, listed.names.first().map(|name| name.units).absent_default(Absent::Empty)),
    };
    found.ok_or(unsupported(api, GdiplusCase::UnloadedFace))
}

/// 渡した中身 `bytes` の書体を、集まり `collection` に加える。`file` はファイルの中身か。
///
/// # 契約
/// - 前: `collection` は渡した集まりのポインタ @caller
/// - 拒む: 書体の印のある読めない中身なら `UnreadableFont`、同じ名前の族が既にあれば `SameFamily`、[`objects::adopt`] の拒むものなら `End`
/// - 後: 読めた面ごとの族を加えた。書体でない中身と em が 0 の面は加えない @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の面を加えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, &[u8], bool) -> Result<(), End>)]
pub(crate) fn add_faces(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: u32, bytes: &[u8], file: bool) -> Result<(), End> {
    let font = match parsed(bytes) {
        Parsed::Font(font) => Rc::new(font),
        Parsed::Nothing => return Ok(()),
        Parsed::Unreadable => return Err(unsupported(api, GdiplusCase::UnreadableFont)),
    };
    for index in 0..font.faces.len() {
        let Some(given) = Given::of(&font, index, file) else { continue };
        let Ok(held) = objects::held_object::<Collection>(ctx, api, collection)? else { return Ok(()) };
        for title in &given.titles {
            if given_named(ctx, &held, &title.units).is_some() || (held.installed && machine_of(ctx).find(&title.units) != Found::Absent) {
                return Err(unsupported(api, GdiplusCase::SameFamily));
            }
        }
        let handle = objects::adopt(ctx, api, Family::Given(given))?;
        if let Ok(kept) = objects::held_mut::<Collection>(ctx, api, collection)? {
            kept.given.push(handle);
        }
    }
    Ok(())
}

/// 機械の集まりが並べる族の番号と、言語を決めない名前。
///
/// # 契約
/// - 後: 測った族のうち、機械の一覧に出す書体 ([`sake::run::FontList::shows`]) の族を、測った順に。GDI の列挙と同じ決め方 @test(sake::guests gdiplist::the_default_host_matches_windows) @test(sake::guests listed::the_supplied_fonts_are_the_installed_families)
pub(super) fn shown_families(ctx: &Ctx<'_, '_, Gdiplus>) -> Vec<(usize, &'static [u16])> {
    let mut shown = Vec::new();
    for (index, listed) in machine_of(ctx).families.iter().enumerate() {
        if needs::shows_family(ctx, listed.titled(ENGLISH)) {
            shown.push((index, listed.titled(0)));
        }
    }
    shown
}

/// 集まり `collection` の族の数。
///
/// # 契約
/// - 後: 渡した書体の族と、持っていれば [`shown_families`] の数 @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
pub(crate) fn family_count(ctx: &Ctx<'_, '_, Gdiplus>, collection: &Collection) -> usize {
    let machine = if collection.installed { shown_families(ctx).len() } else { 0 };
    Families { given: collection.given.len(), machine }.total()
}

/// 集まり `collection` の族の並び。
///
/// # 契約
/// - 拒む: [`machine_family`] の拒むもの
/// - 後: 大文字にした、言語を決めない名前の順の、族のポインタ @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の族のポインタを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Collection) -> Result<Vec<u32>, End>)]
pub(crate) fn listed_families(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: &Collection) -> Result<Vec<u32>, End> {
    let mut named: Vec<(Vec<u16>, u32)> = Vec::new();
    for handle in &collection.given {
        if let Some(Family::Given(given)) = ctx.dll().objects.family(*handle) {
            named.push((raised_name(given.plain()), *handle));
        }
    }
    if collection.installed {
        for (index, name) in shown_families(ctx) {
            let handle = machine_family(ctx, api, index)?;
            named.push((raised_name(name), handle));
        }
    }
    named.sort();
    Ok(named.into_iter().map(|(_, handle)| handle).collect())
}

/// 集まり `handle` を消し、渡した書体の族の借りを一つずつ減らす。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、機械の書体の集まりなら `InstalledCollection` の `End`
/// - 後: 集まりは無く、他に借りられていない族も無い。NULL なら何もしない @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の族を返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<(), End>)]
pub(crate) fn drop_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<(), End> {
    let Ok(collection) = objects::held_object::<Collection>(ctx, api, handle)? else { return Ok(()) };
    if collection.installed {
        return Err(unsupported(api, GdiplusCase::InstalledCollection));
    }
    objects::discard_object::<Collection>(ctx, api, handle)?;
    for family in collection.given {
        // 族の借りを先に 0 にしたゲストでは、族はもう表に無い (Windows は空けたメモリを触る)。
        return_family(ctx, api, family)?.map_err(|_| state("集まりの族のポインタが NULL"))?;
    }
    Ok(())
}
