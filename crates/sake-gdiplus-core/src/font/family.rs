//! GDI+ の書体の族 (GpFontFamily) と、族の集まり (GpFontCollection) の中身。
//!
//! 機械の族はいくらでも借りて返せるが、渡した書体の族は借りの数を持つ (集まりが一つ、名前で探すたびと写すたびに一つ)。0 になった族を Windows は
//! 空けるので、sake は表から外し、後で使えば `UnknownObject` で止まる。

use std::rc::Rc;

use sake_font::sysface::FontFile;
use sake_gdiplus_rules::font::cells::{Cells, Measured, WinLine};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::font::machine::{Listed, same_name};

/// 族の名前の番号 (名前表の nameID)。
const FAMILY_NAME: u16 = 1;
/// 英語 (米国)。
const ENGLISH: u16 = 0x409;
/// 日本語。
const JAPANESE: u16 = 0x411;

/// 渡した書体の族の、一つの言語の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct Title {
    /// 言語。
    language: u16,
    /// 名前。
    pub(crate) units: Vec<u16>,
}

/// 渡した書体の族。
#[derive(Clone, Debug, Save)]
pub struct Given {
    /// 言語ごとの名前 (名前表の順、空でない)。
    pub(crate) titles: Vec<Title>,
    /// 寸法。
    pub(crate) cells: Cells,
    /// 借りの数。0 にはならない。
    pub(crate) holds: u32,
    /// 書体のファイル。
    pub font: Rc<FontFile>,
    /// ファイルの中の面の番号。
    pub index: usize,
    /// ファイルから加えて、まだ寸法を使っていない (初めて使う関数が最後のエラーを 0 にする)。
    pub(crate) unread: bool,
}

/// 書体の族。
#[derive(Clone, Debug, Save)]
pub enum Family {
    /// 機械の族。
    Machine(&'static Listed),
    /// 渡した書体の族。
    Given(Given),
}

/// 族の集まり。
#[derive(Clone, Debug, Default, Save)]
pub struct Collection {
    /// 渡した書体の族のポインタ (加えた順)。
    pub(crate) given: Vec<u32>,
    /// 機械の族も持つか。
    pub(crate) installed: bool,
}

/// 渡した中身を書体として読んだ答え。
pub(crate) enum Parsed {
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
/// - 後: TrueType・OpenType・その集まりの印が頭に無ければ `Nothing`、あって表を読めれば `Font`、他は `Unreadable` @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub(crate) fn parsed(bytes: &[u8]) -> Parsed {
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
    /// - 後: 借りが一つの族 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub(crate) fn of(font: &Rc<FontFile>, index: usize, unread: bool) -> Option<Given> {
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
    /// - 後: 名前表で初めのその言語の名前 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    fn titled(&self, language: u16) -> Option<&Title> {
        self.titles.iter().find(|title| title.language == language)
    }

    /// 言語を決めない名前。
    ///
    /// # 契約
    /// - 後: 英語の名前、無ければ名前表で初めの名前 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub(crate) fn plain(&self) -> &[u16] {
        self.titled(ENGLISH).or(self.titles.first()).map(|title| title.units.as_slice()).absent_default(Absent::Empty)
    }

    /// どれかの言語の名前が `name` か。
    ///
    /// # 契約
    /// - 後: 大文字と小文字の違いの他は同じ名前があれば真 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    pub(crate) fn is_called(&self, name: &[u16]) -> bool {
        self.titles.iter().any(|title| same_name(&title.units, name))
    }
}

impl Family {
    /// 言語 `language` の名前。
    ///
    /// # 契約
    /// - 拒む: 渡した書体に、測っていない言語の名前があって、その言語を聞かれれば `None`
    /// - 後: その言語の名前。無ければ言語を決めない名前 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table) @test(sake::guests gdiplist::the_default_host_matches_windows)
    #[must_use]
    pub fn called(&self, language: u16) -> Option<&[u16]> {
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
    /// - 後: 機械の族は測った名前と文字集合、渡した書体は言語を決めない名前と DEFAULT_CHARSET @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
    #[must_use]
    pub fn face(&self) -> (&[u16], u8) {
        match self {
            Family::Machine(listed) => (listed.face, listed.charset),
            Family::Given(given) => (given.plain(), 1),
        }
    }
}

/// 並びの順を決める、大文字にした名前。
///
/// # 契約
/// - 後: 各々の単位の大文字 @test(sake_gdiplus_core::font::calls::tests::a_machine_family_answers_from_the_table)
pub(crate) fn raised_name(name: &[u16]) -> Vec<u16> {
    name.iter().map(|unit| sake_kernel32_core::ctype::upper(*unit)).collect()
}
