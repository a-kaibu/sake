//! GDI+ の文章の大きさの関数。
//!
//! 測り方は二つある。どの字も [`sake_gdiplus_rules::text::kinds::Traits::simple`] で、行に収まる文章は、字の幅を足すだけ ([`Ruler::sum`])。他は em を 2048 とする整数で
//! 行に割り付ける ([`sake_gdiplus_rules::text::layout::arrange`])。答えの数は [`sake_gdiplus_rules::text::measure`] が決める。測った出力は guest/gdipsize.golden・guest/gdipmeas.golden (数) と
//! guest/gdiplay.golden (割り付け) と guest/gdipbrk.golden (字の種類)。

pub(super) mod draw;
pub(crate) mod ranges;
#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, GpFont, GpFormat, GpGraphics};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake_gdi32::text::sysface::{Face, FontFile};
use sake_gdi32::text::system::glyph_of;
use crate::Gdiplus;
use crate::font::Font;
use crate::font::family::{face_in, use_cells};
use crate::format::{Format, Generic};
use crate::graphics::Graphics;
use crate::objects;
use crate::status::{Answer, Status};
use sake_gdiplus_rules::decoration::Mark;
use sake_vector::real::Real;

use sake_gdiplus_rules::text::{GLUE, SPACE};
use sake_gdiplus_rules::text::kinds::{Kind, traits_of};
use sake_gdiplus_rules::numbering::utf16_bytes;
use sake_gdiplus_rules::page::Zoomed;
use sake_gdiplus_rules::text::layout::{Asked, Dots, Letter, Repeated, Role, Shown, Tabs, Trimming, Untold};
use sake_gdiplus_rules::text::measure::{Advance, Place, Room, Rows, Ruler, Size};

mod metrics;
mod order;

use order::{set_text, order_of};

/// 文章の関数。
pub static APIS: [Api; 1] = [api!(Gdiplus, "GdipMeasureString", measure_string)];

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
pub(super) const MARK: u16 = 0x26;
/// 道の区切り (`\`)。
const SEPARATOR: u16 = 0x5c;
/// 改行の幅を決める字 (`¶`)。
const PILCROW: u16 = 0xb6;
/// 三点リーダー (`…`)。
const ELLIPSIS: u16 = 0x2026;
/// 三点リーダーの無い書体で三つ並べる字 (`.`)。
const STOP: u16 = 0x2e;

/// アクセス キーの印を分けた一字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    /// そのままの字。
    Plain(u16),
    /// 印の後ろの空白。
    Held,
    /// 印。
    Mark,
}

/// 文章 `units` の字。`hotkeys` なら `&` を印として読む。
///
/// # 契約
/// - 後: 印の後ろの `&` は字、空白は行の終わりでも幅に数える空白 @test(sake::guests gdiplay::the_default_host_matches_windows)
fn signs(units: &[u16], hotkeys: bool) -> Vec<Sign> {
    let mut marked = false;
    let mut found = Vec::new();
    for unit in units {
        let sign = match *unit {
            MARK if hotkeys && !marked => Sign::Mark,
            SPACE if marked => Sign::Held,
            unit => Sign::Plain(unit),
        };
        marked = sign == Sign::Mark;
        found.push(sign);
    }
    found
}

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

/// 意味の決まった文字の滑らかさ (`TextRenderingHint` の 1 から 5)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Hint {
    /// SingleBitPerPixelGridFit。
    #[save(1)]
    Solid,
    /// SingleBitPerPixel。
    #[save(2)]
    Bare,
    /// AntiAliasGridFit。
    #[save(3)]
    Fitted,
    /// AntiAlias。
    #[save(4)]
    Fine,
    /// ClearTypeGridFit。
    #[save(5)]
    Color,
}

impl Hint {
    /// 番号 `value` の滑らかさ。
    ///
    /// # 契約
    /// - 拒む: 既定 (0) と、無い番号は `None`
    /// - 後: 1 から 5 の順の滑らかさ @kani(gdiplus_text_hints)
    const fn given(value: u32) -> Option<Hint> {
        match value {
            1 => Some(Hint::Solid),
            2 => Some(Hint::Bare),
            3 => Some(Hint::Fitted),
            4 => Some(Hint::Fine),
            5 => Some(Hint::Color),
            _ => None,
        }
    }

    /// 起動してから初めて置く文章の滑らかさが `first` のときの、既定 (0) の意味。
    ///
    /// Windows は、初めの文章が既定のときだけ画面の設定 (SPI_GETFONTSMOOTHING と SPI_GETFONTSMOOTHINGTYPE) を読む。
    ///
    /// # 契約
    /// - 後: 初めの文章が既定なら、画面の設定 (guest/spi.golden の 1 と 2) の ClearType。他は、設定によらず白黒 @kani(gdiplus_text_hints) @test(sake::guests gdipauto::the_default_host_matches_windows)
    const fn system(first: Option<Hint>) -> Hint {
        match first {
            None => Hint::Color,
            Some(_) => Hint::Solid,
        }
    }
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
        glyph_of(self.font.1, u32::from(unit)).filter(|glyph| *glyph != 0).ok_or(GdiplusCase::AbsentGlyph)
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

/// `GdipMeasureString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 大きさの出力先, 字の数の出力先, 行の数の出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`set_text`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・大きさの出力先のどれかが NULL なら InvalidParameter、長さが -1 より小さければ
///   OutOfMemory で、どれも何も書かない。並べ方が NULL なら既定の並べ方。他は大きさと、NULL でない出力先へ入った字と行の数を書いて Ok @test(sake::guests gdipmeas::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, Va, Va, Va)) -> Result<Reply, End>)]
fn measure_string(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, text, length, font, rect, format, out, fitted, lines): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipMeasureString";
    if let Some(status) = objects::refused_pointers(ctx, &[out, text, rect]) {
        return Ok(status.reply());
    }
    let (_, order) = match order_of(ctx, API, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let size = match set_text(ctx, API, &order, |_, size, _| Ok(size))? {
        Ok(size) => size.absent(Absent::Empty, Size::NONE),
        Err(status) => return Ok(status.reply()),
    };
    let counts = [(fitted, size.letters), (lines, size.lines)];
    if let Err(reply) = ctx.write_or_raise(out, size.bounds.map(|bound| bound.bits().to_le_bytes()).as_flattened())? {
        return Ok(reply);
    }
    for (out, count) in counts {
        let count = u32::try_from(count).map_err(|_| unsupported(API, GdiplusCase::OversizedText))?;
        if out.get() != 0
            && let Err(reply) = ctx.write_or_raise(out, &count.to_le_bytes())?
        {
            return Ok(reply);
        }
    }
    Ok(Status::Ok.reply())
}
