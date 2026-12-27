//! 書体に無い文字の代わりの書体 (IDWriteFontFallback): GetSystemFontFallback と MapCharacters。
//!
//! 文字列はゲストの IDWriteTextAnalysisSource を呼んで読む。呼ぶたびに答えを覚え ([`Mapping`])、初めから辿り直して次に要るものを決める。
//! 規則は [`super::fallback`]。

use sake_save::Save;
use super::cases::DwriteCase;
use sake_dwrite_core::groups::within;
use super::fallback::{Fallbacks, JAPANESE_FALLBACK, Stand, Tongue, WESTERN_FALLBACK};
use super::fonts::{FamilyRow, FontRow, Look};
use super::matching::{Shape, Undecided, first_held, first_of};
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;

mod asking;
mod covering;

pub(super) use asking::{get_system_font_fallback, map_characters, source_answered};
pub(super) use covering::{Cover, Wish, covering, tongue_of};

/// IDWriteFontFallback::MapCharacters。
const API: &str = "IDWriteFontFallback::MapCharacters";

/// 渡す側に、読む前に一度だけ照会されるインターフェイス (公開されていない。guest/dwfallrun.golden の query)。
const ASKED_SOURCE: [u32; 4] = [0x4A1B_37B6, 0x494D_E40B, 0xB1F5_5195, 0x7753_E9BA];

/// 渡す側の、呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Asking {
    /// GetTextAtPosition。
    #[save(1)]
    Text(#[save(1)] usize),
    /// QueryInterface。
    #[save(2)]
    Query,
    /// GetLocaleName。
    #[save(3)]
    Locale,
}

/// 地域の答えの言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Spoken {
    /// 言語。
    #[save(1)]
    pub(super) tongue: Tongue,
    /// 続く長さ。
    #[save(2)]
    pub(super) reach: usize,
}

/// もとの家族を探す集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Base {
    /// 渡された集まり。
    #[save(1)]
    collection: u32,
    /// 頼まれた名前の家族。
    #[save(2)]
    row: &'static FamilyRow,
}

/// 文字を書体へ割り当てる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
#[save(retired(13, 14))]
pub struct Mapping {
    /// 工場。
    #[save(1)]
    factory: u32,
    /// 渡す側 (IDWriteTextAnalysisSource)。
    #[save(2)]
    source: u32,
    /// 範囲の初めの位置。
    #[save(3)]
    start: u32,
    /// 範囲の長さ。
    #[save(4)]
    length: usize,
    /// もとの家族 (名前が無いか、集まりに無ければ `None`)。
    #[save(5)]
    base: Option<Base>,
    /// 頼まれた形。
    #[save(6)]
    wanted: Shape,
    /// 覆った長さの出力先。
    #[save(7)]
    covered: Va,
    /// 書体の出力先。
    #[save(8)]
    font: Va,
    /// 尋ねた順の、文字列の答え。
    #[save(9)]
    answers: Vec<Vec<u16>>,
    /// 照会を済ませたか。
    #[save(10)]
    queried: bool,
    /// 地域の答えの言語と、それが続く長さ (尋ねていなければ `None`)。
    #[save(11)]
    tongue: Option<Spoken>,
    /// 呼んでいる方法。
    #[save(12)]
    asking: Asking,
}

/// 機械の、代わりの書体の表。
///
/// # 契約
/// - 後: ANSI コードページごとの、測った機械の表 @test(sake::guests dwfall::the_default_host_matches_windows)
const fn machine(page: CodePage) -> &'static Fallbacks {
    match page {
        CodePage::Western => &WESTERN_FALLBACK,
        CodePage::Japanese => &JAPANESE_FALLBACK,
    }
}

/// 書体 `look` が `point` を持つか。機械に無い書体のファイルなら分からない (`None`)。
///
/// # 契約
/// - 拒む: 読めない書体のファイルなら `End`
/// - 後: 文字のグリフが 0 でなければ真 @test(sake::guests dwfall::the_default_host_matches_windows)
fn holds(ctx: &Ctx<'_, '_, Dwrite>, look: Look, point: u32) -> Result<Option<bool>, End> {
    let Some((file, face)) = needs::machine_face(ctx, look) else { return Ok(None) };
    Ok(Some(file.glyph(face, point).ok_or(unsupported(API, DwriteCase::BrokenFontFile))? != 0))
}

/// 家族 `row` の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 読めない書体のファイルと、機械に無いファイルの中身で答えが変わるなら `End`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
fn look_with(ctx: &Ctx<'_, '_, Dwrite>, row: &'static FamilyRow, wanted: Shape, point: u32) -> Result<Option<Look>, End> {
    let mut fonts = Vec::new();
    for font in row.real {
        fonts.push((*font, holds(ctx, Look { row: font, added: 0 }, point)?));
    }
    first_held(row, &fonts, wanted).map_err(|Undecided| unsupported(API, DwriteCase::AbsentFontFile))
}

/// 代わりの家族 `stand` (集まりの行は `row`) の書体 `font` が、組の文字 `point` を持つか。
///
/// # 契約
/// - 後: 測った、無い文字の範囲の外なら真 @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
fn stands(stand: &Stand, row: &FamilyRow, font: &FontRow, point: u32) -> bool {
    for lack in stand.lacks {
        if row.fonts.get(host_len(lack.font)).is_some_and(|known| **known == *font) {
            return !within(lack.edges.as_chunks().0, point);
        }
    }
    true
}

/// 代わりの家族 `stand` (集まりの行は `row`) の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 持つ書体が無ければ `None`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
fn stand_with(stand: &Stand, row: &'static FamilyRow, wanted: Shape, point: u32) -> Option<Look> {
    let mut fonts = Vec::new();
    for font in row.real {
        if stands(stand, row, font, point) {
            fonts.push(*font);
        }
    }
    first_of(row, &fonts, wanted)
}
