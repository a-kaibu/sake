//! 族と集まりの表を引き、族を作り、借りて返す。
//!
//! 最後のエラーを変えるのは、機械の書体の集まりを初めて使うときと、ファイルから加えた族の寸法を初めて使うときだけ。変えるべき値は答えと一緒に返す。

use std::rc::Rc;

use sake_font::sysface::FontFile;
use sake_gdiplus_rules::font::cells::Cells;
use sake_gdiplus_rules::numbering::Families;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use crate::cases::GdiplusCase;
use crate::font::family::{Collection, Family, Given, Parsed, parsed, raised_name};
use crate::font::machine::{Found, Machine};
use crate::objects::{held, held_mut, upcoming};

/// 英語 (米国)。
const ENGLISH: u16 = 0x409;

/// 族と集まりの表と、渡したポインタの記録。
pub struct Tables<'a> {
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 族の表。
    pub families: &'a mut BTreeMap<u32, Family>,
    /// 集まりの表。
    pub collections: &'a mut BTreeMap<u32, Collection>,
    /// 渡した機械の族のポインタ (一覧の番号ごと)。
    pub lent: &'a mut BTreeMap<usize, u32>,
    /// 渡した機械の書体の集まりのポインタ。
    pub installed: &'a mut Option<u32>,
    /// 既定のコードページ (機械の書体の表を選ぶ)。
    pub code_page: CodePage,
}

/// 機械の集まりが並べる書体の決め方。
#[derive(Clone, Copy)]
pub struct Listing<'a> {
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// ファイルに面の無い、測った族も並べるか。
    pub unheld: bool,
}

impl Listing<'_> {
    /// 英語の名前が `name` の族を並べるか。
    ///
    /// # 契約
    /// - 後: [`Listing::unheld`] か、ファイルに同じ英語の名前の面があれば真 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    #[must_use]
    pub fn shows(&self, name: &[u16]) -> bool {
        self.unheld || self.files.iter().any(|file| file.faces.iter().any(|face| face.english == name))
    }
}

/// 次の番号に `object` を加える。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: まだ渡していないポインタ @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
fn adopt<T>(made: &mut u32, table: &mut BTreeMap<u32, T>, object: T) -> Result<u32, Halt> {
    let Some((handle, next)) = upcoming(*made) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
    *made = next;
    table.insert(handle, object);
    Ok(handle)
}

impl Tables<'_> {
    /// この機械の書体の表。
    ///
    /// # 契約
    /// - 後: 既定のコードページの Windows で測った表 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    #[must_use]
    pub const fn machine(&self) -> &'static Machine {
        Machine::of(self.code_page)
    }

    /// 機械の書体の集まりのポインタと、最後のエラーに入れる値。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `ObjectsRunOut`
    /// - 後: いつも同じポインタ。初めて使うときだけ、その機械で測った値を最後のエラーにする @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn installed_collection(&mut self) -> Result<(u32, Option<WinError>), Halt> {
        let known = *self.installed;
        if let Some(handle) = known {
            return Ok((handle, None));
        }
        let handle = adopt(self.made, self.collections, Collection { given: Vec::new(), installed: true })?;
        *self.installed = Some(handle);
        Ok((handle, Some(self.machine().opened)))
    }

    /// 機械の族 `index` のポインタ。
    ///
    /// # 契約
    /// - 拒む: 表に無い番号なら `UnlistedFont`、番号が尽きれば `ObjectsRunOut`
    /// - 後: 同じ族ならいつも同じポインタ @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn machine_family(&mut self, index: usize) -> Result<u32, Halt> {
        if let Some(handle) = self.lent.get(&index) {
            return Ok(*handle);
        }
        let Some(listed) = self.machine().families.get(index) else { return Err(Halt::Refused(GdiplusCase::UnlistedFont.into())) };
        let handle = adopt(self.made, self.families, Family::Machine(listed))?;
        self.lent.insert(index, handle);
        Ok(handle)
    }

    /// 集まりの、渡した書体の族のうち、名前が `name` の族のポインタ。
    ///
    /// # 契約
    /// - 後: 加えた順で初めの族。無ければ `None` @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    fn given_named(&self, given: &[u32], name: &[u16]) -> Option<u32> {
        given.iter().copied().find(|handle| matches!(self.families.get(handle), Some(Family::Given(family)) if family.is_called(name)))
    }

    /// 族 `handle` の借りを一つ増やす。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`、借りの数があふれれば `ObjectsRunOut`
    /// - 後: NULL なら InvalidParameter。渡した書体の族の借りは一つ増え、機械の族は変わらない @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn borrow(&mut self, handle: u32) -> Result<Result<(), Status>, Halt> {
        match held_mut(self.families, handle)? {
            Ok(Family::Given(given)) => {
                let Some(holds) = given.holds.checked_add(1) else { return Err(Halt::Refused(GdiplusCase::ObjectsRunOut.into())) };
                given.holds = holds;
            }
            Ok(Family::Machine(_)) => {}
            Err(status) => return Ok(Err(status)),
        }
        Ok(Ok(()))
    }

    /// 族 `handle` の借りを一つ減らす。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`
    /// - 後: NULL なら InvalidParameter。渡した書体の族の借りは一つ減り、0 になれば族は無い。機械の族は変わらない @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn give_back(&mut self, handle: u32) -> Result<Result<(), Status>, Halt> {
        let last = match held_mut(self.families, handle)? {
            Ok(Family::Given(given)) => {
                given.holds = given.holds.saturating_sub(1);
                given.holds == 0
            }
            Ok(Family::Machine(_)) => false,
            Err(status) => return Ok(Err(status)),
        };
        if last {
            self.families.remove(&handle);
        }
        Ok(Ok(()))
    }

    /// 族 `handle` の寸法と、最後のエラーに入れる値。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`
    /// - 後: NULL なら InvalidParameter、他は族の寸法。ファイルから加えた族を初めて使うなら、最後のエラーを 0 にする @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn use_cells(&mut self, handle: u32) -> Result<Result<(Cells, Option<WinError>), Status>, Halt> {
        Ok(match held_mut(self.families, handle)? {
            Ok(Family::Given(given)) => {
                let first = std::mem::replace(&mut given.unread, false);
                Ok((given.cells, first.then_some(WinError::SUCCESS)))
            }
            Ok(Family::Machine(listed)) => Ok((listed.cells, None)),
            Err(status) => Err(status),
        })
    }

    /// 集まり `collection` から名前 `name` の族を探し、借りを一つ増やす。
    ///
    /// # 契約
    /// - 拒む: 測った一覧から決まらない名前なら `UnlistedFont`、[`Tables::machine_family`] の拒むもの
    /// - 後: 族のポインタ。無ければ `None` @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub fn find(&mut self, collection: &Collection, name: &[u16]) -> Result<Option<u32>, Halt> {
        if let Some(handle) = self.given_named(&collection.given, name) {
            return Ok(self.borrow(handle)?.ok().map(|()| handle));
        }
        if !collection.installed {
            return Ok(None);
        }
        match self.machine().find(name) {
            Found::Family(index) => self.machine_family(index).map(Some),
            Found::Absent => Ok(None),
            Found::Unlisted => Err(Halt::Refused(GdiplusCase::UnlistedFont.into())),
        }
    }

    /// 渡した中身 `bytes` の書体を、集まり `collection` に加える。`file` はファイルの中身か。
    ///
    /// # 契約
    /// - 前: `collection` は渡した集まりのポインタ @caller
    /// - 拒む: 書体の印のある読めない中身なら `UnreadableFont`、同じ名前の族が既にあれば `SameFamily`、番号が尽きれば `ObjectsRunOut`
    /// - 後: 読めた面ごとの族を加えた。書体でない中身と em が 0 の面は加えない @test(sake::guests gdipfam::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 前の面を加えた後で止まる
    pub fn add_faces(&mut self, collection: u32, bytes: &[u8], file: bool) -> Result<(), Halt> {
        let font = match parsed(bytes) {
            Parsed::Font(font) => Rc::new(font),
            Parsed::Nothing => return Ok(()),
            Parsed::Unreadable => return Err(Halt::Refused(GdiplusCase::UnreadableFont.into())),
        };
        for index in 0..font.faces.len() {
            let Some(given) = Given::of(&font, index, file) else { continue };
            let Ok(into) = held(self.collections, collection)? else { return Ok(()) };
            for title in &given.titles {
                if self.given_named(&into.given, &title.units).is_some() || (into.installed && self.machine().find(&title.units) != Found::Absent) {
                    return Err(Halt::Refused(GdiplusCase::SameFamily.into()));
                }
            }
            let handle = adopt(self.made, self.families, Family::Given(given))?;
            if let Ok(kept) = held_mut(self.collections, collection)? {
                kept.given.push(handle);
            }
        }
        Ok(())
    }

    /// 機械の集まりが並べる族の番号と、言語を決めない名前。
    ///
    /// # 契約
    /// - 後: 測った族のうち、`listing` が並べる族を、測った順に。GDI の列挙と同じ決め方 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests listed::the_supplied_fonts_are_the_installed_families)
    fn shown(&self, listing: Listing<'_>) -> Vec<(usize, &'static [u16])> {
        let mut shown = Vec::new();
        for (index, family) in self.machine().families.iter().enumerate() {
            if listing.shows(family.titled(ENGLISH)) {
                shown.push((index, family.titled(0)));
            }
        }
        shown
    }

    /// 集まり `collection` の族の数。
    ///
    /// # 契約
    /// - 後: 渡した書体の族と、持っていれば機械の族の数 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    #[must_use]
    pub fn count(&self, collection: &Collection, listing: Listing<'_>) -> usize {
        let machine = if collection.installed { self.shown(listing).len() } else { 0 };
        Families { given: collection.given.len(), machine }.total()
    }

    /// 集まり `collection` の族の並び。
    ///
    /// # 契約
    /// - 拒む: [`Tables::machine_family`] の拒むもの
    /// - 後: 大文字にした、言語を決めない名前の順の、族のポインタ @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    /// - 失敗: 変えうる self — 前の族のポインタを作った後で止まる
    pub fn listed(&mut self, collection: &Collection, listing: Listing<'_>) -> Result<Vec<u32>, Halt> {
        let mut named: Vec<(Vec<u16>, u32)> = Vec::new();
        for handle in &collection.given {
            if let Some(Family::Given(given)) = self.families.get(handle) {
                named.push((raised_name(given.plain()), *handle));
            }
        }
        if collection.installed {
            for (index, name) in self.shown(listing) {
                let handle = self.machine_family(index)?;
                named.push((raised_name(name), handle));
            }
        }
        named.sort();
        Ok(named.into_iter().map(|(_, handle)| handle).collect())
    }

    /// 集まり `handle` を消し、渡した書体の族の借りを一つずつ減らす。
    ///
    /// # 契約
    /// - 拒む: 知らないポインタは `UnknownObject`、機械の書体の集まりなら `InstalledCollection`、集まりの族のポインタが NULL なら `UnknownObject`
    /// - 後: 集まりは無く、他に借りられていない族も無い。NULL なら何もしない @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    /// - 失敗: 変えうる self — 前の族を返した後で止まる
    pub fn drop_collection(&mut self, handle: u32) -> Result<(), Halt> {
        let Ok(collection) = held(self.collections, handle)? else { return Ok(()) };
        if collection.installed {
            return Err(Halt::Refused(GdiplusCase::InstalledCollection.into()));
        }
        let Some(collection) = self.collections.remove(&handle) else { return Ok(()) };
        for family in collection.given {
            // 族の借りを先に 0 にしたゲストでは、族はもう表に無く、`UnknownObject` で止まる (Windows は空けたメモリを触る)。
            if self.give_back(family)?.is_err() {
                return Err(Halt::Refused(GdiplusCase::UnknownObject.into()));
            }
        }
        Ok(())
    }
}
