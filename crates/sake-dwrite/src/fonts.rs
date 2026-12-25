//! DirectWrite のシステムの書体の集まり: 家族と書体の表と、名前からの家族の引き方。表は Windows 実機の出力からビルドで作る
//! (build/dwfonts.rs): 1252 の設定は CI の Windows Server の guest/dwfonts・dwfresh・dwtypo・dwtypofresh の .golden、932 の設定は日本語版
//! Windows 11 実機 (808 の PC) の .ja-golden。

use sake_save::{Input, LoadError, Save, Writer};

use super::matching::Shape;
use super::naming::simulated;
use sake::win::kernel32::ctype::upper;

/// 地域の名前と文字列の並び。
pub(super) type Strings = &'static [(&'static str, &'static str)];

/// 太字の模倣 (DWRITE_FONT_SIMULATIONS_BOLD)。
pub(super) const BOLD: u32 = 1;
/// 斜体の模倣 (DWRITE_FONT_SIMULATIONS_OBLIQUE)。
pub(super) const OBLIQUE: u32 = 2;

/// 集まりの一つの書体。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FontRow {
    /// 模倣を除いた書体の番号: 同じ書体なら、どの方式の集まりの行も、模倣した行も、同じ番号。
    pub(super) instance: u32,
    /// 太さ・幅・傾き。
    pub(super) shape: Shape,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    pub(super) simulations: u32,
    /// 記号の書体か (BOOL)。
    pub(super) symbol: u32,
    /// 設計の寸法 (DWRITE_FONT_METRICS の並び)。
    pub(super) metrics: [u16; 10],
    /// 書体の名前。
    pub(super) names: Strings,
    /// 実体の種類 (DWRITE_FONT_FACE_TYPE)。
    pub(super) kind: u32,
    /// ファイルの中の実体の番号。
    pub(super) index: u32,
    /// ファイルの中の実体の数。
    pub(super) faces: u32,
    /// 字の数。
    pub(super) glyphs: u32,
    /// ファイルの道筋。
    pub(super) path: &'static str,
}

/// 集まりの一つの家族。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FamilyRow {
    /// 家族の名前。
    pub(super) names: Strings,
    /// 書体の並び。
    pub(super) fonts: &'static [&'static FontRow],
    /// 模倣していない書体の、もとの書体の集まりの中の順 (形の合う順に並べる前の並び。規則は build/dwfonts.rs の `stored`)。
    pub(super) real: &'static [&'static FontRow],
}

/// 一つの機械のシステムの書体の集まり。
#[derive(Debug)]
pub(super) struct Collections {
    /// 太さ・幅・傾きの方式の、初めの家族の並び。
    pub(super) shapes: &'static [FamilyRow],
    /// 太さ・幅・傾きの方式の、更新を確かめた後の家族の並び。
    pub(super) shapes_renewed: &'static [FamilyRow],
    /// 活字の家族の方式の、初めの家族の並び。
    pub(super) typographic: &'static [FamilyRow],
    /// 活字の家族の方式の、更新を確かめた後の家族の並び。
    pub(super) typographic_renewed: &'static [FamilyRow],
}

include!(concat!(env!("OUT_DIR"), "/dwfonts_table.rs"));

/// 全ての家族の並びと、保存に書く番号。
const LISTS: [(u32, &[FamilyRow]); 8] = [
    (1, WESTERN.shapes),
    (2, WESTERN.shapes_renewed),
    (3, WESTERN.typographic),
    (4, WESTERN.typographic_renewed),
    (5, JAPANESE.shapes),
    (6, JAPANESE.shapes_renewed),
    (7, JAPANESE.typographic),
    (8, JAPANESE.typographic_renewed),
];

/// 同じ家族を持つ初めの並びの番号と、家族の初めの名前で書く。並びに家族を足しても、前の保存は同じ家族を指す。
impl Save for &'static FamilyRow {
    fn save(&self, out: &mut Writer) {
        let list = LISTS.iter().find(|(_, rows)| rows.contains(self)).map(|(number, _)| *number);
        (list, self.names.first().map(|(_, name)| String::from(*name))).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static FamilyRow, LoadError> {
        let (list, name) = <(Option<u32>, Option<String>)>::load(input)?;
        let (_, rows) = LISTS.iter().find(|(number, _)| Some(*number) == list).ok_or(LoadError::Newer)?;
        rows.iter().find(|row| row.names.first().map(|(_, name)| *name) == name.as_deref()).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
        <(Option<u32>, Option<String>)>::shape(shapes)
    }
}

/// 書体の行の、保存に書く見分け。行の番号は表を作り直すと変わるので、名前と実体で引き直す。
#[derive(Debug, PartialEq, Eq, Save)]
struct Named {
    /// 書体の家族。
    #[save(1)]
    family: &'static FamilyRow,
    /// 書体の初めの名前。
    #[save(2)]
    name: Option<String>,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    #[save(3)]
    simulations: u32,
    /// ファイルの道筋。
    #[save(4)]
    path: String,
    /// ファイルの中の実体の番号。
    #[save(5)]
    index: u32,
}

/// 書体の行 `row` は家族 `family` の `named` か。
///
/// # 契約
/// - 後: 家族と名前と実体の見分けが全て同じなら真 @test(every_font_comes_back_from_a_save)
fn named(family: &'static FamilyRow, row: &FontRow) -> Named {
    Named { family, name: row.names.first().map(|(_, name)| String::from(*name)), simulations: row.simulations, path: String::from(row.path), index: row.index }
}

/// 行を持つ初めの家族と、その中での見分けで書く。
impl Save for &'static FontRow {
    fn save(&self, out: &mut Writer) {
        let family = LISTS.iter().flat_map(|(_, families)| families.iter()).find(|family| family.fonts.contains(self));
        family.map(|family| named(family, self)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static FontRow, LoadError> {
        let wanted = <Option<Named>>::load(input)?.ok_or(LoadError::Newer)?;
        let family = wanted.family;
        family.fonts.iter().find(|row| named(family, row) == wanted).copied().ok_or(LoadError::Newer)
    }

    fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
        <Option<Named>>::shape(shapes)
    }
}

/// 集まりから選んだ書体: 表の行と、頼まれた形のために足した模倣。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Look {
    /// 表の行。
    #[save(1)]
    pub(super) row: &'static FontRow,
    /// 足した模倣 (DWRITE_FONT_SIMULATIONS)。行の番号で選んだ書体は 0。
    #[save(2)]
    pub(super) added: u32,
}

/// 書体の実体を分ける鍵: 同じ工場で鍵の同じ書体は、一つの実体を分け合う (guest/dwobj.golden の face、guest/dwsim.golden)。
///
/// 書体の番号は表を作り直すと変わるので、番号でなく、番号を持つ書体を保存する。
#[derive(Clone, Copy, Debug, Save)]
#[save(transparent)]
pub(super) struct FaceKey(Look);

impl FaceKey {
    /// 分けるもの: 模倣を除いた書体の番号 (一つのファイルから幾つもの太さ・幅・大きさ向けの形を作る可変の書体も分ける) と、模倣。
    ///
    /// # 契約
    /// - 後: 選んだ書体の番号と、合わせた模倣 @kani(dwrite_face_keys)
    const fn parts(self) -> (u32, u32) {
        (self.0.row.instance, self.0.simulations())
    }
}

impl PartialEq for FaceKey {
    fn eq(&self, other: &FaceKey) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for FaceKey {}

/// 書体の、答える番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    /// 太さ (DWRITE_FONT_WEIGHT)。
    Weight,
    /// 幅 (DWRITE_FONT_STRETCH)。
    Stretch,
    /// 傾き (DWRITE_FONT_STYLE)。
    Style,
    /// 記号の書体か (BOOL)。
    Symbol,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    Simulations,
    /// 実体の種類 (DWRITE_FONT_FACE_TYPE)。
    Kind,
    /// ファイルの中の実体の番号。
    Index,
    /// 字の数。
    Glyphs,
}

impl Look {
    /// 番号 `word`。
    ///
    /// # 契約
    /// - 後: 太さ・幅・傾きと模倣は、足した模倣の後の値。他は表の行の値 @kani(dwrite_look_answers) @test(sake::guests dwsim::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
    pub(super) const fn look_number(self, word: Word) -> u32 {
        match word {
            Word::Weight => self.shape().weight.cast_unsigned(),
            Word::Stretch => self.shape().stretch.cast_unsigned(),
            Word::Style => self.shape().style.cast_unsigned(),
            Word::Symbol => self.row.symbol,
            Word::Simulations => self.simulations(),
            Word::Kind => self.row.kind,
            Word::Index => self.row.index,
            Word::Glyphs => self.row.glyphs,
        }
    }

    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    ///
    /// # 契約
    /// - 後: 行の模倣と足した模倣を合わせたもの @test(sake::guests dwsim::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの並びでも (合わせるだけ)
    pub(super) const fn simulations(self) -> u32 {
        self.row.simulations | self.added
    }

    /// 太さ・幅・傾き。
    ///
    /// # 契約
    /// - 後: 行の形。足した太字は太さ 700、足した斜体は傾き 1 @test(sake::guests dwsim::the_default_host_matches_windows)
    pub(super) const fn shape(self) -> Shape {
        self.row.shape.simulated(self.added)
    }

    /// 地域ごとの名前。
    ///
    /// # 契約
    /// - 後: 模倣を足していなければ行の名前。足していれば、英語の名前から作った en-us の名前一つ ([`simulated`]) @test(sake::guests dwsim::the_default_host_matches_windows)
    pub(super) fn names(self) -> Texts {
        if self.added == 0 {
            return texts(self.row.names);
        }
        let mut names = Texts::new();
        for (locale, name) in self.row.names {
            if *locale == ENGLISH {
                names.push(((*locale).to_owned(), simulated(name, self.added).encode_utf16().collect()));
            }
        }
        names
    }

    /// 書体の実体を分ける鍵。
    ///
    /// # 契約
    /// - 後: 模倣を除いた書体の番号と、合わせた模倣 @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
    pub(super) const fn key(self) -> FaceKey {
        FaceKey(self)
    }
}

/// 模倣した書体の名前の地域。
const ENGLISH: &str = "en-us";

/// 地域の名前と、その地域の文字列 (UTF-16) の並び: IDWriteLocalizedStrings の中身。
pub(super) type Texts = Vec<(String, Vec<u16>)>;

/// 表の文字列の並びの写し。
///
/// # 契約
/// - 後: 同じ順の、地域と UTF-16 の文字列 @kani(dwrite_table_texts) @test(sake::guests dwfont::the_default_host_matches_windows)
pub(super) fn texts(strings: Strings) -> Texts {
    strings.iter().map(|(locale, text)| ((*locale).to_owned(), text.encode_utf16().collect())).collect()
}

/// 家族の並び `families` の中の、実体の鍵が `key` の書体と、その家族。
///
/// # 契約
/// - 拒む: 鍵の同じ書体が無ければ `None`
/// - 後: 並びの順で初めの、鍵の同じ書体。並びに無い模倣を足した書体なら、模倣の前の書体に足したもの @kani(dwrite_face_keys) @test(sake::guests dwsim::the_default_host_matches_windows)
///
/// 篩型で絞らない: 鍵はどの値でも (表を引くだけ)
pub(super) fn font_of(families: &'static [FamilyRow], key: FaceKey) -> Option<(&'static FamilyRow, Look)> {
    for added in [0, key.0.simulations()] {
        for family in families {
            for row in family.fonts {
                let look = Look { row, added };
                if (added == 0 || row.simulations == 0) && look.key() == key {
                    return Some((family, look));
                }
            }
        }
    }
    None
}

/// `name` と `given` が、大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: 単位ごとの大文字の写しが全て同じなら真 @kani(dwrite_names_alike) @test(sake::guests dwfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (比べるだけ)
pub(super) fn alike(name: &str, given: &[u16]) -> bool {
    name.encode_utf16().map(upper).eq(given.iter().copied().map(upper))
}

/// 並び `families` の、名前 `given` の家族の番号。
///
/// # 契約
/// - 拒む: どの地域の名前とも違えば `None`
/// - 後: どれかの地域の名前が、大文字と小文字を区別せずに同じ家族 @test(sake::guests dwfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (比べるだけ)
pub(super) fn family_named(families: &[FamilyRow], given: &[u16]) -> Option<usize> {
    families.iter().position(|family| family.names.iter().any(|(_, name)| alike(name, given)))
}

#[cfg(test)]
mod tests {
    use super::{FamilyRow, LISTS, Look};
    use sake_save::{read, write};

    #[test]
    fn every_family_comes_back_from_a_save() {
        for (_, rows) in LISTS {
            for row in rows {
                assert!(read::<&'static FamilyRow>(&write(&row)).is_ok_and(|back| back == row), "{:?}", row.names);
            }
        }
    }

    #[test]
    fn every_font_comes_back_from_a_save() {
        for row in LISTS.iter().flat_map(|(_, families)| families.iter()).flat_map(|family| family.fonts) {
            let look = Look { row, added: 0 };
            assert_eq!(read(&write(&look)), Ok(look));
        }
    }
}

#[cfg(kani)]
mod proofs;
