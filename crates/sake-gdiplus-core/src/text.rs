//! GDI+ の文章の大きさの関数。
//!
//! 測り方は二つある。どの字も [`sake_gdiplus_rules::text::kinds::Traits::simple`] で、行に収まる文章は、字の幅を足すだけ ([`Ruler::sum`])。他は em を 2048 とする整数で
//! 行に割り付ける ([`sake_gdiplus_rules::text::layout::arrange`])。答えの数は [`sake_gdiplus_rules::text::measure`] が決める。測った出力は guest/gdipsize.golden・guest/gdipmeas.golden (数) と
//! guest/gdiplay.golden (割り付け) と guest/gdipbrk.golden (字の種類)。

pub mod calls;
mod draw;
mod kinds;
mod metrics;
mod order;
pub mod outline;
mod ranges;
#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use sake_font::sysface::{Face, FontFile};
use sake_gdiplus_rules::decoration::Mark;
use sake_gdiplus_rules::format::Format;
use sake_gdiplus_rules::text::{GLUE, SPACE};
use sake_gdiplus_rules::text::kinds::{Kind, traits_of};
use sake_gdiplus_rules::text::layout::{Asked, Dots, Letter, Repeated, Role, Shown, Tabs, Trimming, Untold};
use sake_gdiplus_rules::text::measure::{Advance, Place, Room, Rows, Ruler, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

use crate::cases::GdiplusCase;
use crate::font::typeface::Font;

pub use kinds::Hint;
use kinds::{Sign, signs};

/// 右から左 (DirectionRightToLeft) と縦 (DirectionVertical) の旗。
const TURNED: u32 = 3;
/// 終わりの空白も測る旗 (MeasureTrailingSpaces)。
const TRAILING: u32 = 0x800;
/// 折り返さない旗 (NoWrap)。
const NO_WRAP: u32 = 0x1000;
/// 全て入る行だけを数える旗 (LineLimit)。
const LINE_LIMIT: u32 = 0x2000;
/// 幅と高さで切らない旗 (NoClip)。
const NO_CLIP: u32 = 0x4000;
/// いつも行に割り付ける旗 (Windows の内部の旗 0x40000000)。
const ALWAYS_LAID: u32 = 0x4000_0000;
/// 数字をその国の数字に置き換える (StringDigitSubstituteNational)。
const NATIONAL: u32 = 2;
/// 国の数字が 0 から 9 の、測った言語 (既定・英語・日本語)。
const PLAIN_DIGITS: [u16; 3] = [0, 0x409, 0x411];
/// 終わりの 0 で終わる文章の長さ。
const TO_THE_END: i32 = -1;
/// アクセス キーの印 (`&`)。
const MARK: u16 = 0x26;
/// 道の区切り (`\`)。
const SEPARATOR: u16 = 0x5c;
/// 改行の幅を決める字 (`¶`)。
const PILCROW: u16 = 0xb6;
/// 三点リーダー (`…`)。
const ELLIPSIS: u16 = 0x2026;
/// 三点リーダーの無い書体で三つ並べる字 (`.`)。
const STOP: u16 = 0x2e;
/// 道の削り方 (StringTrimmingEllipsisPath) の番号。
const PATH: u32 = 5;

/// 行に割り付けた文章。
#[derive(Debug, Default)]
struct Laid {
    /// 字。
    letters: Vec<Letter>,
    /// タブの位置。
    tabs: Tabs,
    /// 入った行。
    lines: Vec<Shown>,
}

/// 測る文章。
struct Text<'a> {
    /// 文字の滑らかさ。
    hint: Hint,
    /// 字。
    signs: &'a [Sign],
    /// 書体のファイルと面。
    font: (&'a FontFile, &'a Face),
    /// 測り方。
    ruler: Ruler,
    /// 普通の太さの書体から太字を作るか。
    bold: bool,
    /// 斜体を合成するか。
    slanted: bool,
    /// 引く線。
    marks: [Option<Mark>; 2],
    /// 並べ方。
    format: &'a Format,
    /// 置く所。
    place: Place,
}

impl Text<'_> {
    /// 並べ方の旗 `flag` があるか。
    const fn has(&self, flag: u32) -> bool {
        self.format.flags & flag != 0
    }

    /// 字 `unit` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`
    /// - 後: [`Text::glyph`] の幅 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    fn advance(&self, unit: u16) -> Result<Advance, GdiplusCase> {
        self.glyph(self.found(unit)?).ok_or(GdiplusCase::AbsentGlyph)
    }

    /// 字 `unit` のグリフ。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`
    /// - 後: 0 でない番号 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    fn found(&self, unit: u16) -> Result<u16, GdiplusCase> {
        self.font.1.glyph_of(u32::from(unit)).filter(|glyph| *glyph != 0).ok_or(GdiplusCase::AbsentGlyph)
    }

    /// グリフ `glyph` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 送り幅か、太らせるグリフの輪郭を読めなければ `None`
    /// - 後: hmtx の送り幅 (表より後ろのグリフは最後の幅)。太らせるのは輪郭のあるグリフだけ @test(sake::guests gdipmeas::the_default_host_matches_windows)
    fn glyph(&self, glyph: u16) -> Option<Advance> {
        let (file, face) = self.font;
        let units = face.advances.get(usize::from(glyph)).or(face.advances.last()).copied()?;
        let bold = self.bold && file.has_outline(face, glyph)?;
        Some(Advance { units, bold })
    }

}

/// 文章の置き方。
enum Setting {
    /// 字を足すだけの一行。字ごとの、書体の細かさの幅。
    Summed(Vec<i32>),
    /// 行に割り付けた文章。
    Laid(Laid),
}

/// 置く文章の頼み。
struct Order {
    /// 文章。
    units: Vec<u16>,
    /// 描く先の文字の滑らかさ (`TextRenderingHint`)。
    hint: u32,
    /// フォント。
    font: Font,
    /// 並べ方。
    format: Format,
    /// 文章の座標の長さ 1 の画素の数。描く先の単位の画素の数に、ワールド変換の倍率を掛けたもの。
    dots: Real,
    /// 文章の座標での em の大きさ。
    em: Real,
    /// 長方形。
    rect: [Real; 4],
    /// いつも行に割り付けるか。字の範囲を測るときは、字を足すだけの測り方をしない。
    laid: bool,
}

