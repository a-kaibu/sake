//! 書体に無い文字の代わりの書体 (IDWriteFontFallback): GetSystemFontFallback と MapCharacters。
//!
//! 文字列はゲストの IDWriteTextAnalysisSource を呼んで読む。呼ぶたびに答えを覚え ([`Mapping`])、初めから辿り直して次に要るものを決める。
//! 規則は [`super::fallback`]。

use sake_save::Save;
use sake_dwrite_core::fallback::{Fallbacks, JAPANESE_FALLBACK, WESTERN_FALLBACK};
use super::fonts::FamilyRow;
use super::matching::Shape;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::portable::WordOut;

mod asking;
mod covering;

pub(super) use asking::{map_characters, source_answered};
pub(super) use covering::{covering, user_tongue};
pub(super) use sake_dwrite_core::fallback::covering::{Cover, Spoken, Wish, tongue_of};

/// IDWriteFontFallback::MapCharacters。
const API: &str = "IDWriteFontFallback::MapCharacters";

/// 渡す側に、読む前に一度だけ照会されるインターフェイス (公開されていない。guest/dwfallrun.golden の query)。
const ASKED_SOURCE: [u32; 4] = [0x4A1B_37B6, 0x494D_E40B, 0xB1F5_5195, 0x7753_E9BA];

/// 渡す側の、呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Asking {
    /// GetTextAtPosition。
    Text(usize),
    /// QueryInterface。
    Query,
    /// GetLocaleName。
    Locale,
}

/// もとの家族を探す集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Base {
    /// 渡された集まり。
    collection: u32,
    /// 頼まれた名前の家族。
    row: &'static FamilyRow,
}

/// 文字を書体へ割り当てる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Mapping {
    /// 工場。
    factory: u32,
    /// 渡す側 (IDWriteTextAnalysisSource)。
    source: u32,
    /// 範囲の初めの位置。
    start: u32,
    /// 範囲の長さ。
    length: usize,
    /// もとの家族 (名前が無いか、集まりに無ければ `None`)。
    base: Option<Base>,
    /// 頼まれた形。
    wanted: Shape,
    /// 覆った長さの出力先。
    covered: Va,
    /// 書体の出力先。
    font: WordOut,
    /// 尋ねた順の、文字列の答え。
    answers: Vec<Vec<u16>>,
    /// 照会を済ませたか。
    queried: bool,
    /// 地域の答えの言語と、それが続く長さ (尋ねていなければ `None`)。
    tongue: Option<Spoken>,
    /// 呼んでいる方法。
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
