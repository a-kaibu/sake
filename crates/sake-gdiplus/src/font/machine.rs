//! 機械の書体の族の表 (Windows 実機の guest/gdiplist.golden と日本語版の guest/gdiplist.ja-golden から build/families.rs が作る) と、その引き方。

use sake_num::{Absent, OrAbsent as _};
use sake_save::{Input, LoadError, Save, Writer};
use sake::run::CodePage;
use sake::win::error::WinError;
use sake_gdiplus_rules::font::cells::Cells;
use sake::win::kernel32::ctype;

/// 一つの言語の名前。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Called {
    /// 言語。
    pub(super) language: u16,
    /// 名前 (31 単位まで)。
    pub(super) units: &'static [u16],
}

/// LOGFONT から選んだ書体。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Drawn {
    /// 族の番号。
    pub(super) family: usize,
    /// 書式。
    pub(super) style: u32,
}

/// 測った文字集合の番号。
const CHARSETS: [u8; 3] = [0, 1, 128];
/// 測った太さと斜体。
const SHAPES: [(u32, bool); 4] = [(0, false), (400, false), (700, false), (400, true)];

/// 測った LOGFONT の答え: [`CHARSETS`] の各々の [`SHAPES`]。`None` は GDI+ で使えない書体。
type Shapes = [Option<Drawn>; 12];

/// 一つの族。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// 言語ごとの名前。初めは英語。並びに無い言語の名前は、言語 0 の名前 (それも無ければ英語の名前)。
    pub(super) names: &'static [Called],
    /// LOGFONT に書く名前。
    pub(super) face: &'static [u16],
    /// 寸法。
    pub(super) cells: Cells,
    /// LOGFONT に書く文字集合。
    pub(super) charset: u8,
    /// 全ての高さと太さを測った族か。
    pub(super) whole: bool,
    /// 英語の名前の LOGFONT の選ぶ書体。
    shapes: Shapes,
}

impl Listed {
    /// 言語 `language` の名前。
    ///
    /// # 契約
    /// - 後: その言語の名前。並びに無ければ言語 0 の名前、それも無ければ英語の名前 @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipfont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 言語はどの値でも
    pub(super) fn titled(&self, language: u16) -> &'static [u16] {
        let of = |language: u16| self.names.iter().find(|name| name.language == language);
        of(language).or_else(|| of(0)).or(self.names.first()).map(|name| name.units).absent_default(Absent::Empty)
    }
}

/// 表の機械 (コードページ) と、族の英語の名前で書く。並びに族を足しても、前の保存は同じ族を指す。
impl Save for &'static Listed {
    fn save(&self, out: &mut Writer) {
        let page = [CodePage::Western, CodePage::Japanese].into_iter().find(|page| Machine::of(*page).families.contains(self));
        (page, self.names.first().map(|called| called.units.to_vec())).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Listed, LoadError> {
        let (page, name) = <(Option<CodePage>, Option<Vec<u16>>)>::load(input)?;
        let machine = Machine::of(page.ok_or(LoadError::Newer)?);
        machine.families.iter().find(|listed| listed.names.first().map(|called| called.units) == name.as_deref()).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
        <(Option<CodePage>, Option<Vec<u16>>)>::shape(shapes)
    }
}

/// 族でない名前。
#[derive(Debug)]
struct Other {
    /// 名前。
    name: &'static [u16],
    /// 別名の指す族の番号。族が無ければ `None`。
    family: Option<usize>,
    /// この名前の LOGFONT の選ぶ書体。
    shapes: Shapes,
}

/// 一つの機械の書体。
#[derive(Debug)]
pub(super) struct Machine {
    /// 族 (大文字にした、言語 0 の名前の順)。
    pub(super) families: &'static [Listed],
    /// 族でない名前。
    others: &'static [Other],
    /// 共通の族 (サンセリフ・セリフ・等幅) の番号。
    pub(super) shared: [usize; 3],
    /// lfHeight が 0 の LOGFONT の em。
    pub(super) default_em: u32,
    /// 機械の書体の集まりを初めて使った後の最後のエラー。
    pub(super) opened: WinError,
}

include!(concat!(env!("OUT_DIR"), "/families_table.rs"));
include!(concat!(env!("OUT_DIR"), "/families_932_table.rs"));

/// LOGFONT の選ぶもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selected<T> {
    /// 選んだもの。
    Of(T),
    /// 書体を作れない。
    Refused,
    /// 測っていない。
    Unmeasured,
}

/// 名前を引いた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// 族の番号。
    Family(usize),
    /// 族が無い。
    Absent,
    /// 測った一覧からは決まらない名前。
    Unlisted,
}

/// 名前 `one` と `other` は、大文字と小文字の違いの他は同じか。
///
/// # 契約
/// - 後: 長さが同じで、各々の単位の大文字が同じなら真 @test(sake::guests gdipfam::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の並びでも
pub(super) fn same_name(one: &[u16], other: &[u16]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(a, b)| ctype::upper(*a) == ctype::upper(*b))
}

impl Machine {
    /// コードページ `code_page` の Windows の書体。
    ///
    /// # 契約
    /// - 後: その機械で測った表 @test(sake::guests gdiplist::the_default_host_matches_windows) @test(sake::guests gdiplist_matches_japanese_windows)
    pub(super) const fn of(code_page: CodePage) -> &'static Machine {
        match code_page {
            CodePage::Western => &WESTERN,
            CodePage::Japanese => &JAPANESE,
        }
    }

    /// どれかの言語の名前が `name` の族の番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 一覧の中の番号 @test(sake::guests gdiplist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの単位の並びでも
    fn listed(&self, name: &[u16]) -> Option<usize> {
        self.families.iter().position(|family| family.names.iter().any(|called| same_name(called.units, name)))
    }

    /// 名前 `name` の族 (GdipCreateFontFamilyFromName)。
    ///
    /// # 契約
    /// - 後: 族の名前と別名は測った族、測った名前か ASCII だけの他の名前は `Absent`。英語の名前は全て測ったが、他の言語の名前は測った言語だけなので、ASCII でない他の名前は `Unlisted` @test(sake::guests gdiplist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの単位の並びでも
    pub(super) fn find(&self, name: &[u16]) -> Found {
        if let Some(index) = self.listed(name) {
            return Found::Family(index);
        }
        if let Some(other) = self.others.iter().find(|other| same_name(other.name, name)) {
            return other.family.map(Found::Family).absent(Absent::NotFound, Found::Absent);
        }
        if name.iter().all(|unit| *unit < 0x80) { Found::Absent } else { Found::Unlisted }
    }

    /// 名前 `name`・文字集合 `charset`・太さ `weight`・斜体 `italic` の LOGFONT の選ぶ書体。
    ///
    /// # 契約
    /// - 後: 測った書体。GDI+ で使えない書体なら `Refused`、測っていない名前か文字集合か太さなら `Unmeasured` @test(sake::guests gdiplist::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: LOGFONT の値はどの値でも
    pub(super) fn drawn(&self, name: &[u16], charset: u8, shape: (u32, bool)) -> Selected<&'static Drawn> {
        let shapes = match self.listed(name) {
            Some(index) => self.families.get(index).map(|listed| &listed.shapes),
            None => self.others.iter().find(|other| same_name(other.name, name)).map(|other| &other.shapes),
        };
        let row = CHARSETS.iter().position(|known| *known == charset);
        let column = SHAPES.iter().position(|known| *known == shape);
        let (Some(shapes), Some(row), Some(column)) = (shapes, row, column) else { return Selected::Unmeasured };
        match shapes.as_chunks::<{ SHAPES.len() }>().0.get(row).and_then(|answers| answers.get(column)) {
            Some(Some(drawn)) => Selected::Of(drawn),
            Some(None) => Selected::Refused,
            None => Selected::Unmeasured,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CodePage, Listed, Machine};

    /// 表の全ての族は、保存して読むと同じ行に戻る。
    #[test]
    fn every_family_loads_as_itself() {
        for page in [CodePage::Western, CodePage::Japanese] {
            for listed in Machine::of(page).families {
                let same: &'static Listed = sake_save::read(&sake_save::write(&listed)).unwrap();
                assert_eq!(same, listed);
            }
        }
    }
}
