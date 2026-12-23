//! GDI+ の書体の族 (GpFontFamily) と、族の集まり (GpFontCollection) の中身。
//!
//! 機械の族はいくらでも借りて返せるが、渡した書体の族は借りの数を持つ (集まりが一つ、名前で探すたびと写すたびに一つ)。0 になった族を Windows は
//! 空けるので、sake は表から外し、後で使えば [`GdiplusCase::UnknownObject`] で止まる。

use std::rc::Rc;

use crate::end::End;
use crate::run::CodePage;
use crate::win::api::unsupported;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::text::sysface::{Face, FontFile};
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::cells::{Cells, Measured};
use crate::win::gdiplus::font::machine::{Found, Listed, Machine, same_name};
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;
use crate::win::state;

/// 族の名前の番号 (名前表の nameID)。
const FAMILY_NAME: u16 = 1;
/// 英語 (米国)。
const ENGLISH: u16 = 0x409;
/// 日本語。
const JAPANESE: u16 = 0x411;

/// 渡した書体の族の、一つの言語の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Title {
    /// 言語。
    language: u16,
    /// 名前。
    units: Vec<u16>,
}

/// 渡した書体の族。
#[derive(Clone, Debug)]
pub(in crate::win) struct Given {
    /// 言語ごとの名前 (名前表の順、空でない)。
    titles: Vec<Title>,
    /// 寸法。
    cells: Cells,
    /// 借りの数。0 にはならない。
    holds: u32,
    /// 書体のファイル。
    font: Rc<FontFile>,
    /// ファイルの中の面の番号。
    index: usize,
    /// ファイルから加えて、まだ寸法を使っていない (初めて使う関数が最後のエラーを 0 にする)。
    unread: bool,
}

/// 書体の族。
#[derive(Clone, Debug)]
pub(in crate::win) enum Family {
    /// 機械の族。
    Machine(&'static Listed),
    /// 渡した書体の族。
    Given(Given),
}

/// 族の集まり。
#[derive(Clone, Debug, Default)]
pub(in crate::win) struct Collection {
    /// 渡した書体の族のポインタ (加えた順)。
    given: Vec<u32>,
    /// 機械の族も持つか。
    installed: bool,
}

/// 渡した中身を書体として読んだ答え。
enum Parsed {
    /// 書体。
    Font(FontFile),
    /// 書体でない。
    Nothing,
    /// 書体の印はあるが、sake が読めない。
    Unreadable,
}

/// 渡した中身 `bytes` を書体として読む。
///
/// # 契約
/// - 後: TrueType・OpenType・その集まりの印が頭に無ければ `Nothing`、あって表を読めれば `Font`、他は `Unreadable` @test(sake::guests gdipfam::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Parsed)]
fn parsed(bytes: &[u8]) -> Parsed {
    match bytes.first_chunk::<4>() {
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf") => FontFile::parse(bytes).map_or(Parsed::Unreadable, Parsed::Font),
        Some(_) | None => Parsed::Nothing,
    }
}

impl Given {
    /// ファイル `font` の面 `index` の族。`unread` はファイルから加えたか。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、em が 0 か、族の名前が無ければ `None`
    /// - 後: 借りが一つの族 @test(sake::guests gdipfam::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 面の番号はどの値でも (無い面は断る)
    #[flux_rs::spec(fn(&Rc<FontFile>, usize, bool) -> Option<Given>)]
    fn of(font: &Rc<FontFile>, index: usize, unread: bool) -> Option<Given> {
        let face = font.faces.get(index)?;
        let outline = &face.outline;
        let win_descent = u16::try_from(face.win_line.checked_sub(u32::from(face.win_ascent))?).ok()?;
        let cells = Cells::of(Measured { em: face.upm, selection: outline.selection, win_ascent: face.win_ascent, win_descent, typo: outline.typo, mac: outline.mac })?;
        let mut titles = Vec::new();
        for spelling in &face.spellings {
            if spelling.id == FAMILY_NAME {
                titles.push(Title { language: spelling.language, units: spelling.units.clone() });
            }
        }
        if titles.is_empty() { None } else { Some(Given { titles, cells, holds: 1, font: Rc::clone(font), index, unread }) }
    }

    /// 言語 `language` の名前。
    ///
    /// # 契約
    /// - 拒む: その言語の名前が無ければ `None`
    /// - 後: 名前表で初めのその言語の名前 @test(sake::guests gdipfam::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 言語はどの値でも
    #[flux_rs::spec(fn(&Self, u16) -> Option<&Title>)]
    fn titled(&self, language: u16) -> Option<&Title> {
        self.titles.iter().find(|title| title.language == language)
    }

    /// 言語を決めない名前。
    ///
    /// # 契約
    /// - 後: 英語の名前、無ければ名前表で初めの名前 @test(sake::guests gdipfam::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの単位の並びでも
    #[flux_rs::spec(fn(&Self) -> &[u16])]
    fn plain(&self) -> &[u16] {
        self.titled(ENGLISH).or(self.titles.first()).map_or(&[], |title| &title.units)
    }

    /// どれかの言語の名前が `name` か。
    ///
    /// # 契約
    /// - 後: 大文字と小文字の違いの他は同じ名前があれば真 @test(sake::guests gdipfam::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの単位の並びでも
    #[flux_rs::spec(fn(&Self, &[u16]) -> bool)]
    fn is_called(&self, name: &[u16]) -> bool {
        self.titles.iter().any(|title| same_name(&title.units, name))
    }
}

impl Family {
    /// 言語 `language` の名前。
    ///
    /// # 契約
    /// - 拒む: 渡した書体に、測っていない言語の名前があって、その言語を聞かれれば `None`
    /// - 後: その言語の名前。無ければ言語を決めない名前 @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 言語はどの値でも
    #[flux_rs::spec(fn(&Self, u16) -> Option<&[u16]>)]
    pub(super) fn called(&self, language: u16) -> Option<&[u16]> {
        match self {
            Family::Machine(listed) => Some(listed.titled(language)),
            Family::Given(given) => match given.titled(language) {
                Some(title) if matches!(language, ENGLISH | JAPANESE) => Some(&title.units),
                Some(_) => None,
                None => Some(given.plain()),
            },
        }
    }

    /// LOGFONT に書く名前と文字集合。
    ///
    /// # 契約
    /// - 後: 機械の族は測った名前と文字集合、渡した書体は言語を決めない名前と DEFAULT_CHARSET @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> (&[u16], u8))]
    pub(super) fn face(&self) -> (&[u16], u8) {
        match self {
            Family::Machine(listed) => (listed.face, listed.charset),
            Family::Given(given) => (given.plain(), 1),
        }
    }
}

/// 並びの順を決める、大文字にした名前。
///
/// # 契約
/// - 後: 各々の単位の大文字 @test(sake::guests gdipfam::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の並びでも
#[flux_rs::spec(fn(&[u16]) -> Vec<u16>)]
fn raised_name(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| crate::win::kernel32::ctype::upper(*unit)).collect()
}

/// この機械の書体の表。
///
/// # 契約
/// - 後: 既定のコードページの Windows で測った表 @test(sake::guests gdiplist::the_default_host_matches_windows) @test(sake::guests gdiplist_matches_japanese_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Ctx<Gdiplus>) -> &Machine)]
pub(super) const fn machine_of(ctx: &Ctx<'_, '_, Gdiplus>) -> &'static Machine {
    let code_page: CodePage = ctx.core().code_page;
    Machine::of(code_page)
}

/// 機械の書体の集まりのポインタ。初めて使うなら作って、最後のエラーをその機械で測った値にする。
///
/// # 契約
/// - 拒む: [`objects::adopt`] の拒むもの
/// - 後: いつも同じポインタ @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号の作り方は objects が決める
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str) -> Result<u32, End>)]
pub(super) fn installed_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str) -> Result<u32, End> {
    if let Some(handle) = ctx.dll().objects.installed {
        return Ok(handle);
    }
    let handle = objects::adopt(ctx, api, Collection { given: Vec::new(), installed: true })?;
    ctx.dll_mut().objects.installed = Some(handle);
    ctx.set_last_error(machine_of(ctx).opened)?;
    Ok(handle)
}

/// 機械の族 `index` のポインタ。
///
/// # 契約
/// - 拒む: [`objects::adopt`] の拒むもの、表に無い番号なら `UnlistedFont` の `End`
/// - 後: 同じ族ならいつも同じポインタ @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`objects::adopt`] と同じ
///
/// 篩型で絞らない: 番号は表の番号
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, usize) -> Result<u32, End>)]
pub(super) fn machine_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, index: usize) -> Result<u32, End> {
    let known = ctx.dll().objects.lent.get(&index).copied();
    if let Some(handle) = known {
        return Ok(handle);
    }
    let listed = machine_of(ctx).families.get(index).ok_or(unsupported(api, GdiplusCase::UnlistedFont))?;
    let handle = objects::adopt(ctx, api, Family::Machine(listed))?;
    ctx.dll_mut().objects.lent.insert(index, handle);
    Ok(handle)
}

/// 集まり `collection` の、渡した書体の族のうち、名前が `name` の族のポインタ。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 加えた順で初めの族 @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 名前はどの単位の並びでも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &Collection, &[u16]) -> Option<u32>)]
fn given_named(ctx: &Ctx<'_, '_, Gdiplus>, collection: &Collection, name: &[u16]) -> Option<u32> {
    for handle in &collection.given {
        if let Some(Family::Given(given)) = ctx.dll().objects.family(*handle)
            && given.is_called(name)
        {
            return Some(*handle);
        }
    }
    None
}

/// 集まり `collection` から名前 `name` の族を探し、借りを一つ増やす。
///
/// # 契約
/// - 拒む: [`machine_family`] の拒むもの、測った一覧から決まらない名前なら `UnlistedFont` の `End`
/// - 後: 族のポインタ。無ければ `None` @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 族のポインタを作った後で止まる
///
/// 篩型で絞らない: 名前はどの単位の並びでも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Collection, &[u16]) -> Result<Option<u32>, End>)]
pub(super) fn find_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: &Collection, name: &[u16]) -> Result<Option<u32>, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(), Status>, End>)]
pub(super) fn borrow_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(), Status>, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`objects::discard_object`] と同じ
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(), Status>, End>)]
pub(super) fn return_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(), Status>, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<Cells, Status>, End>)]
pub(in crate::win::gdiplus) fn use_cells(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<Cells, Status>, End> {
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str, u32) -> Result<(&FontFile, &Face), End>)]
pub(in crate::win::gdiplus) fn face_in<'a>(ctx: &'a Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<(&'a FontFile, &'a Face), End> {
    let found = match ctx.dll().objects.family(handle).ok_or(unsupported(api, GdiplusCase::UnknownObject))? {
        Family::Given(Given { font, index, .. }) => font.faces.get(*index).map(|face| (&**font, face)),
        Family::Machine(listed) => needs::system_face(ctx, listed.names.first().map_or(&[], |name| name.units)),
    };
    found.ok_or(unsupported(api, GdiplusCase::UnloadedFace))
}

/// 渡した中身 `bytes` の書体を、集まり `collection` に加える。`file` はファイルの中身か。
///
/// # 契約
/// - 前: `collection` は渡した集まりのポインタ @caller
/// - 拒む: 書体の印のある読めない中身なら `UnreadableFont`、同じ名前の族が既にあれば `SameFamily`、[`objects::adopt`] の拒むものなら `End`
/// - 後: 読めた面ごとの族を加えた。書体でない中身と em が 0 の面は加えない @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を加えた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, &[u8], bool) -> Result<(), End>)]
pub(super) fn add_faces(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: u32, bytes: &[u8], file: bool) -> Result<(), End> {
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
/// - 後: 測った族のうち、機械の一覧に出す書体 ([`crate::run::FontList::shows`]) の族を、測った順に。GDI の列挙と同じ決め方 @test(sake::guests gdiplist::the_default_host_matches_windows) @test(sake::guests listed::the_supplied_fonts_are_the_installed_families)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Ctx<Gdiplus>) -> Vec<(usize, &[u16])>)]
fn shown_families(ctx: &Ctx<'_, '_, Gdiplus>) -> Vec<(usize, &'static [u16])> {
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
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &Collection) -> usize)]
pub(super) fn family_count(ctx: &Ctx<'_, '_, Gdiplus>, collection: &Collection) -> usize {
    let machine = if collection.installed { shown_families(ctx).len() } else { 0 };
    collection.given.len().saturating_add(machine)
}

/// 集まり `collection` の族の並び。
///
/// # 契約
/// - 拒む: [`machine_family`] の拒むもの
/// - 後: 大文字にした、言語を決めない名前の順の、族のポインタ @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の族のポインタを作った後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &Collection) -> Result<Vec<u32>, End>)]
pub(super) fn listed_families(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: &Collection) -> Result<Vec<u32>, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の族を返した後で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<(), End>)]
pub(super) fn drop_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<(), End> {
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
