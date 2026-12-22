//! DirectWrite のシステムの書体の集まり: 家族と書体の表と、名前からの家族の引き方。表は Windows 実機の出力からビルドで作る
//! (build/dwfonts.rs): 1252 の設定は CI の Windows Server の guest/dwfonts.golden。

use super::matching::Shape;
use super::naming::simulated;
use crate::win::kernel32::ctype::upper;

/// 地域の名前と文字列の並び。
pub(super) type Strings = &'static [(&'static str, &'static str)];

/// 太字の模倣 (DWRITE_FONT_SIMULATIONS_BOLD)。
pub(super) const BOLD: u32 = 1;
/// 斜体の模倣 (DWRITE_FONT_SIMULATIONS_OBLIQUE)。
pub(super) const OBLIQUE: u32 = 2;

/// 集まりの一つの書体。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FontRow {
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
    pub(super) fonts: &'static [FontRow],
}

include!(concat!(env!("OUT_DIR"), "/dwfonts_table.rs"));

/// 集まりから選んだ書体: 表の行と、頼まれた形のために足した模倣。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    /// 表の行。
    pub(super) row: &'static FontRow,
    /// 足した模倣 (DWRITE_FONT_SIMULATIONS)。行の番号で選んだ書体は 0。
    pub(super) added: u32,
}

/// 書体の実体を分ける鍵: 同じ工場で鍵の同じ書体は、一つの実体を分け合う (guest/dwobj.golden の face、guest/dwsim.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FaceKey {
    /// ファイルの道筋。
    path: &'static str,
    /// ファイルの中の実体の番号。
    index: u32,
    /// 模倣。
    simulations: u32,
    /// 形 (一つの実体から幾つもの太さと幅を作る可変の書体を分ける)。
    shape: Shape,
}

impl Look {
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    ///
    /// # 契約
    /// - 後: 行の模倣と足した模倣を合わせたもの @test(sake::guests dwsim::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの並びでも (合わせるだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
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
        self.row.names.iter().filter(|(locale, _)| *locale == ENGLISH).map(|(locale, name)| ((*locale).to_owned(), simulated(name, self.added).encode_utf16().collect())).collect()
    }

    /// 書体の実体を分ける鍵。
    ///
    /// # 契約
    /// - 後: 道筋・番号・模倣・形 @test(sake::guests dwobj::the_default_host_matches_windows)
    pub(super) const fn key(self) -> FaceKey {
        FaceKey { path: self.row.path, index: self.row.index, simulations: self.simulations(), shape: self.shape() }
    }
}

/// 模倣した書体の名前の地域。
const ENGLISH: &str = "en-us";

/// 地域の名前と、その地域の文字列 (UTF-16) の並び: IDWriteLocalizedStrings の中身。
pub(super) type Texts = Vec<(String, Vec<u16>)>;

/// 表の文字列の並びの写し。
///
/// # 契約
/// - 後: 同じ順の、地域と UTF-16 の文字列 @test(sake::guests dwfont::the_default_host_matches_windows)
pub(super) fn texts(strings: Strings) -> Texts {
    strings.iter().map(|(locale, text)| ((*locale).to_owned(), text.encode_utf16().collect())).collect()
}

/// 家族の並び `families` の中の、実体の鍵が `key` の書体と、その家族。
///
/// # 契約
/// - 拒む: 鍵の同じ書体が無ければ `None`
/// - 後: 並びの順で初めの、鍵の同じ書体。並びに無い模倣を足した書体なら、模倣の前の書体に足したもの @test(sake::guests dwsim::the_default_host_matches_windows)
///
/// 篩型で絞らない: 鍵はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FamilyRow], FaceKey) -> Option<(&FamilyRow, Look)>)]
pub(super) fn font_of(families: &'static [FamilyRow], key: FaceKey) -> Option<(&'static FamilyRow, Look)> {
    for added in [0, key.simulations] {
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
/// - 後: 単位ごとの大文字の写しが全て同じなら真 @test(sake::guests dwfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (比べるだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> bool)]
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
#[flux_rs::spec(fn(&[FamilyRow], &[u16]) -> Option<usize>)]
pub(super) fn family_named(families: &[FamilyRow], given: &[u16]) -> Option<usize> {
    families.iter().position(|family| family.names.iter().any(|(_, name)| alike(name, given)))
}
