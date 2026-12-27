//! GDI+ の書体の族 (GpFontFamily) と、族の集まり (GpFontCollection) の中身。
//!
//! 機械の族はいくらでも借りて返せるが、渡した書体の族は借りの数を持つ (集まりが一つ、名前で探すたびと写すたびに一つ)。0 になった族を Windows は
//! 空けるので、sake は表から外し、後で使えば [`GdiplusCase::UnknownObject`] で止まる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use std::rc::Rc;

use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::text::sysface::{Face, FontFile};
use crate::Gdiplus;
use sake_gdiplus_rules::font::cells::{Cells, Measured, WinLine};
use sake_gdiplus_rules::numbering::Families;
use crate::font::machine::{Found, Listed, Machine, same_name};
use crate::needs;
use crate::objects;
use crate::status::Status;
use sake::win::state;

mod queries;

pub(super) use queries::{find_family, borrow_family, return_family, add_faces, family_count, listed_families, drop_collection};
pub(crate) use queries::{use_cells, face_in};

/// 族の名前の番号 (名前表の nameID)。
const FAMILY_NAME: u16 = 1;
/// 英語 (米国)。
const ENGLISH: u16 = 0x409;
/// 日本語。
const JAPANESE: u16 = 0x411;

/// 渡した書体の族の、一つの言語の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Title {
    /// 言語。
    #[save(1)]
    language: u16,
    /// 名前。
    #[save(2)]
    units: Vec<u16>,
}

/// 渡した書体の族。
#[derive(Clone, Debug, Save)]
pub(crate) struct Given {
    /// 言語ごとの名前 (名前表の順、空でない)。
    #[save(1)]
    titles: Vec<Title>,
    /// 寸法。
    #[save(2)]
    cells: Cells,
    /// 借りの数。0 にはならない。
    #[save(3)]
    holds: u32,
    /// 書体のファイル。
    #[save(4)]
    font: Rc<FontFile>,
    /// ファイルの中の面の番号。
    #[save(5)]
    index: usize,
    /// ファイルから加えて、まだ寸法を使っていない (初めて使う関数が最後のエラーを 0 にする)。
    #[save(6)]
    unread: bool,
}

/// 書体の族。
#[derive(Clone, Debug, Save)]
pub(crate) enum Family {
    /// 機械の族。
    #[save(1)]
    Machine(#[save(1)] &'static Listed),
    /// 渡した書体の族。
    #[save(2)]
    Given(#[save(1)] Given),
}

/// 族の集まり。
#[derive(Clone, Debug, Default, Save)]
pub(crate) struct Collection {
    /// 渡した書体の族のポインタ (加えた順)。
    #[save(1)]
    given: Vec<u32>,
    /// 機械の族も持つか。
    #[save(2)]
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
fn parsed(bytes: &[u8]) -> Parsed {
    match bytes.first_chunk::<4>() {
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf") => FontFile::parse(bytes).map(Parsed::Font).absent(Absent::Declined, Parsed::Unreadable),
        Some(_) | None => Parsed::Nothing,
    }
}

impl Given {
    /// ファイル `font` の面 `index` の族。`unread` はファイルから加えたか。
    ///
    /// # 契約
    /// - 拒む: 面が無いか、em が 0 か、族の名前が無ければ `None`
    /// - 後: 借りが一つの族 @test(sake::guests gdipfam::the_default_host_matches_windows)
    fn of(font: &Rc<FontFile>, index: usize, unread: bool) -> Option<Given> {
        let face = font.faces.get(index)?;
        let outline = &face.outline;
        let win_descent = WinLine { line: face.win_line, ascent: face.win_ascent }.descent()?;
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
    fn titled(&self, language: u16) -> Option<&Title> {
        self.titles.iter().find(|title| title.language == language)
    }

    /// 言語を決めない名前。
    ///
    /// # 契約
    /// - 後: 英語の名前、無ければ名前表で初めの名前 @test(sake::guests gdipfam::the_default_host_matches_windows)
    fn plain(&self) -> &[u16] {
        self.titled(ENGLISH).or(self.titles.first()).map(|title| title.units.as_slice()).absent_default(Absent::Empty)
    }

    /// どれかの言語の名前が `name` か。
    ///
    /// # 契約
    /// - 後: 大文字と小文字の違いの他は同じ名前があれば真 @test(sake::guests gdipfam::the_default_host_matches_windows)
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
fn raised_name(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| sake_kernel32_core::ctype::upper(*unit)).collect()
}

/// この機械の書体の表。
///
/// # 契約
/// - 後: 既定のコードページの Windows で測った表 @test(sake::guests gdiplist::the_default_host_matches_windows) @test(sake::guests gdiplist_matches_japanese_windows)
pub(super) const fn machine_of(ctx: &Ctx<'_, '_, Gdiplus>) -> &'static Machine {
    let code_page: CodePage = ctx.core().code_page;
    Machine::of(code_page)
}

/// 機械の書体の集まりのポインタ。初めて使うなら作って、最後のエラーをその機械で測った値にする。
///
/// # 契約
/// - 拒む: [`objects::adopt`] の拒むもの
/// - 後: いつも同じポインタ @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — [`objects::adopt`] と同じ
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

