//! GDI+ の文章の大きさの関数。
//!
//! 測り方は二つある。どの字も [`kinds::Traits::simple`] で、行に収まる文章は、字の幅を足すだけ ([`Ruler::sum`])。他は em を 2048 とする整数で
//! 行に割り付ける ([`layout::arrange`])。答えの数は [`measure`] が決める。測った出力は guest/gdipsize.golden・guest/gdipmeas.golden (数) と
//! guest/gdiplay.golden (割り付け) と guest/gdipbrk.golden (字の種類)。

mod kinds;
mod layout;
mod measure;
#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::gdi32::text::sysface::{Face, FontFile};
use crate::win::gdi32::text::system::glyph_of;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::Font;
use crate::win::gdiplus::font::family::{face_in, use_cells};
use crate::win::gdiplus::format::{Format, Generic};
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;
use crate::win::real::Real;

use self::kinds::{Kind, traits_of};
use self::layout::{Asked, Dots, Letter, Role, Tabs, Trimming, Untold};
use self::measure::{Advance, Place, Room, Rows, Ruler, Size};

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
const MARK: u16 = 0x26;
/// 空白。
const SPACE: u16 = 0x20;
/// 改行しない空白。
const GLUE: u16 = 0xa0;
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
///
/// 篩型で絞らない: 文章はどの単位の並びでも
#[flux_rs::spec(fn(&[u16], bool) -> Vec<Sign>)]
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

/// 測る文章。
struct Text<'a> {
    /// 字。
    signs: &'a [Sign],
    /// 書体のファイルと面。
    font: (&'a FontFile, &'a Face),
    /// 測り方。
    ruler: Ruler,
    /// 普通の太さの書体から太字を作るか。
    bold: bool,
    /// 並べ方。
    format: &'a Format,
    /// 置く所。
    place: Place,
}

impl Text<'_> {
    /// 並べ方の旗 `flag` があるか。
    ///
    /// # 契約
    /// - 後: ビットが立っていれば真
    ///
    /// 篩型で絞らない: 旗はどの値でも
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    const fn has(&self, flag: u32) -> bool {
        self.format.flags & flag != 0
    }

    /// 字 `unit` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`
    /// - 後: [`Text::glyph`] の幅 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 字はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self, u16) -> Result<Advance, GdiplusCase>)]
    fn advance(&self, unit: u16) -> Result<Advance, GdiplusCase> {
        let glyph = glyph_of(self.font.1, u32::from(unit)).filter(|glyph| *glyph != 0);
        glyph.and_then(|glyph| self.glyph(glyph)).ok_or(GdiplusCase::AbsentGlyph)
    }

    /// グリフ `glyph` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 送り幅か、太らせるグリフの輪郭を読めなければ `None`
    /// - 後: hmtx の送り幅 (表より後ろのグリフは最後の幅)。太らせるのは輪郭のあるグリフだけ @test(sake::guests gdipmeas::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, u16) -> Option<Advance>)]
    fn glyph(&self, glyph: u16) -> Option<Advance> {
        let (file, face) = self.font;
        let units = face.advances.get(usize::from(glyph)).or(face.advances.last()).copied()?;
        let bold = self.bold && file.has_outline(face, glyph)?;
        Some(Advance { units, bold })
    }

    /// 字を足すだけの測り方の答え。
    ///
    /// # 契約
    /// - 拒む: 面に無い字があれば `AbsentGlyph`、印の他に字が無ければ `MarkedLine`。行に割り付ける文章なら `Ok(None)`
    /// - 後: [`Ruler::sum`] の答え @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdiplay::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Result<Option<Size>, GdiplusCase>)]
    fn summed(&self) -> Result<Option<Size>, GdiplusCase> {
        let simple = |sign: &Sign| match sign {
            Sign::Plain(unit) => traits_of(*unit).is_some_and(|traits| traits.simple),
            Sign::Held | Sign::Mark => true,
        };
        if self.has(ALWAYS_LAID) || !self.signs.iter().all(simple) {
            return Ok(None);
        }
        if self.signs.iter().all(|sign| *sign == Sign::Mark) {
            return Err(GdiplusCase::MarkedLine);
        }
        let mut widths = Vec::new();
        for sign in self.signs {
            widths.push(match sign {
                Sign::Plain(unit) => self.ruler.summed(self.advance(*unit)?),
                Sign::Held => self.ruler.summed(self.advance(SPACE)?),
                Sign::Mark => 0,
            });
        }
        let blanks = self.signs.iter().rev().take_while(|sign| matches!(sign, Sign::Plain(SPACE) | Sign::Held)).count();
        let blanks = if self.has(TRAILING) { 0 } else { blanks };
        let fitting = !self.has(NO_WRAP) || self.format.trimming != 0;
        Ok(self.ruler.sum(&widths, blanks, self.place, fitting))
    }

    /// 行に割り付ける一字。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`、測っていない字なら `UnmeasuredLetter`、幅が 32 ビットに入らなければ `OversizedText`
    /// - 後: 改行しない空白の幅は、空白の幅 @test(sake::guests gdiplay::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Sign) -> Result<Letter, GdiplusCase>)]
    fn letter(&self, sign: Sign) -> Result<Letter, GdiplusCase> {
        let (role, drawn) = match sign {
            Sign::Mark => (Role::Mark, None),
            Sign::Held => (Role::Held, Some(SPACE)),
            Sign::Plain(0x09) => (Role::Tab, None),
            Sign::Plain(0x0a) => (Role::Feed, None),
            Sign::Plain(0x0d) => (Role::Hidden, None),
            Sign::Plain(unit) => {
                let kind = traits_of(unit).and_then(|traits| traits.kind).ok_or(GdiplusCase::UnmeasuredLetter)?;
                (if kind == Kind::Space { Role::Space } else { Role::Ink(kind) }, Some(if unit == GLUE { SPACE } else { unit }))
            }
        };
        let advance = match drawn {
            // 空白は、輪郭の無いグリフでも太字の分だけ広がる。
            Some(SPACE) => self.laid(Advance { bold: self.bold, ..self.advance(SPACE)? }, true)?,
            Some(unit) => self.laid(self.advance(unit)?, true)?,
            None => 0,
        };
        Ok(Letter { role, advance, separator: sign == Sign::Plain(SEPARATOR) })
    }

    /// 送り幅 `width` の、行に割り付ける測り方の幅。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに入らなければ `OversizedText`
    /// - 後: [`Ruler::laid`] の幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[flux_rs::spec(fn(&Self, Advance, bool) -> Result<i64, GdiplusCase>)]
    fn laid(&self, width: Advance, tracked: bool) -> Result<i64, GdiplusCase> {
        let laid = self.ruler.laid(width, tracked);
        if laid < 0 { Err(GdiplusCase::OversizedText) } else { Ok(laid) }
    }

    /// 削った所に置く点。
    ///
    /// # 契約
    /// - 拒む: 書体に `…` も `.` も無ければ `AbsentGlyph`、[`Text::laid`] の拒むもの
    /// - 後: `…` が一つ、無ければ `.` が三つ @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    fn dots(&self) -> Result<Dots, GdiplusCase> {
        let (pieces, count, width) = match self.advance(ELLIPSIS) {
            Ok(width) => (1, 1, width),
            Err(_) => (3, 3, self.advance(STOP)?),
        };
        let of = |tracked| self.laid(width, tracked).map(|width| width.saturating_mul(count));
        Ok(Dots { pieces, plain: of(false)?, tracked: of(true)? })
    }

    /// タブの位置。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに入らなければ `OversizedText`
    /// - 後: 始めの幅と間隔を足した位置を、行に割り付ける細かさに丸めた位置 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    fn tabs(&self) -> Result<Tabs, GdiplusCase> {
        let grid = |stop: Real| match self.ruler.gridded(stop) {
            units if units < 0 => Err(GdiplusCase::OversizedText),
            units => Ok(i64::from(units)),
        };
        let mut at = self.format.first_stop;
        let mut stops = Vec::new();
        for width in &self.format.stops {
            at = at + *width;
            stops.push(grid(at)?);
        }
        Ok(Tabs { stops, last: grid(self.format.stops.last().copied().unwrap_or(Real::ZERO))? })
    }

    /// 行に割り付ける測り方の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない字・書体に無い字・測っていない削り方・大き過ぎる長さなら、その場合
    /// - 後: [`layout::arrange`] の割り付けの、[`Ruler::boxed`] の答え @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Result<Size, GdiplusCase>)]
    fn arranged(&self) -> Result<Size, GdiplusCase> {
        let [_, _, width, height] = self.place.rect;
        let limit = match self.ruler.room(width) {
            Room::Free => None,
            Room::Of(limit) => Some(limit),
            Room::Nothing => return self.ruler.boxed(None, self.place).ok_or(GdiplusCase::OversizedText),
        };
        let mut letters = Vec::new();
        for sign in self.signs {
            letters.push(self.letter(*sign)?);
        }
        let trimming = match self.format.trimming {
            0 => Trimming::None,
            1 => Trimming::Character,
            2 => Trimming::Word,
            3 => Trimming::EllipsisCharacter,
            4 => Trimming::EllipsisWord,
            _ => Trimming::EllipsisPath,
        };
        let rows = match trimming {
            _ if self.has(LINE_LIMIT) => Rows::Whole,
            Trimming::None => Rows::Any,
            Trimming::Character | Trimming::Word | Trimming::EllipsisCharacter | Trimming::EllipsisWord | Trimming::EllipsisPath => Rows::Quarter,
        };
        let newline = self.advance(PILCROW).ok().or(self.glyph(0)).ok_or(GdiplusCase::AbsentGlyph)?;
        let asked = Asked {
            limit,
            wraps: !self.has(NO_WRAP),
            rows: self.ruler.rows(height, rows),
            trimming,
            trailing: self.has(TRAILING),
            newline: self.laid(newline, true)?,
            dots: self.dots()?,
            tabs: self.tabs()?,
        };
        let fit = layout::arrange(&letters, &asked).map_err(|untold| match untold {
            Untold::Marked => GdiplusCase::MarkedLine,
            Untold::Trailing => GdiplusCase::TrailingTrim,
            Untold::Narrow => GdiplusCase::NarrowTrim,
            Untold::Path => GdiplusCase::PathTrim,
        })?;
        self.ruler.boxed(Some(fit), self.place).ok_or(GdiplusCase::OversizedText)
    }
}

/// 長さ `length` の文章 `text` を読む。
///
/// # 契約
/// - 拒む: 終わりの 0 が無ければ `OversizedText` の `End`
/// - 後: -1 なら 0 の前まで、他は `length` 単位。触れられなければ access violation の答え @test(sake::guests gdipmeas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va, i32) -> Result<Result<Vec<u16>, Reply>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, text: Va, length: i32) -> Result<Result<Vec<u16>, Reply>, End> {
    if length == TO_THE_END {
        let read = abi::read_wide(ctx.process(), ctx.env(), text, host_len(i32::MAX.cast_unsigned())).or_fault()?;
        return match ctx.or_raise(read) {
            Ok(Some(wide)) => Ok(Ok(wide.units().to_vec())),
            Ok(None) => Err(unsupported(api, GdiplusCase::OversizedText)),
            Err(reply) => Ok(Err(reply)),
        };
    }
    let bytes = host_len(length.max(0).cast_unsigned().saturating_mul(2));
    let read = abi::read_vec(ctx.process(), ctx.env(), text, bytes).or_fault()?;
    Ok(ctx.or_raise(read).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()))
}

/// 文章 `units` を、フォント `font` と並べ方 `format` で長方形 `rect` に置いた大きさ。
///
/// # 契約
/// - 拒む: [`use_cells`] と [`face_in`] の拒むもの、測っていない文章と並べ方なら、その場合の `End`
/// - 後: 文章が空なら全て 0。他は [`Text::summed`]、それが決めなければ [`Text::arranged`] の答え @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, &[u16], (Font, &Format), (Real, [Real; 4])) -> Result<Result<Size, Status>, End>)]
fn size_text(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, units: &[u16], (font, format): (Font, &Format), (dots, rect): (Real, [Real; 4])) -> Result<Result<Size, Status>, End> {
    let cells = match use_cells(ctx, api, font.owner())? {
        Ok(cells) => cells,
        Err(status) => return Ok(Err(status)),
    };
    if units.is_empty() {
        return Ok(Ok(Size::NONE));
    }
    if format.flags & TURNED != 0 {
        return Err(unsupported(api, GdiplusCase::TurnedText));
    }
    if format.digits.substitute == NATIONAL && !PLAIN_DIGITS.contains(&format.digits.language) && units.iter().any(|unit| (0x30..=0x39).contains(unit)) {
        return Err(unsupported(api, GdiplusCase::SubstitutedDigits));
    }
    let (file, face) = face_in(ctx, api, font.owner())?;
    let ruler = Ruler { size: font.sized(dots), cells, typographic: format.typographic };
    let place = Place { rect, align: format.align, line_align: format.line_align, clips: format.flags & NO_CLIP == 0 };
    let signs = signs(units, format.hotkey != 0);
    let text = Text { signs: &signs, font: (file, face), ruler, bold: font.emboldens(face), format, place };
    let summed = if ruler.sums(dots) { text.summed().map_err(|case| unsupported(api, case))? } else { None };
    let size = match summed {
        Some(size) => size,
        None if file.reshapes(face) => return Err(unsupported(api, GdiplusCase::ReshapingFace)),
        None if !ruler.is_measurable() => return Err(unsupported(api, GdiplusCase::OversizedText)),
        None => text.arranged().map_err(|case| unsupported(api, case))?,
    };
    Ok(Ok(size))
}

/// `GdipMeasureString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 大きさの出力先, 字の数の出力先, 行の数の出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`size_text`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・大きさの出力先のどれかが NULL なら InvalidParameter、長さが -1 より小さければ
///   OutOfMemory で、どれも何も書かない。並べ方が NULL なら既定の並べ方。他は大きさと、NULL でない出力先へ入った字と行の数を書いて Ok @test(sake::guests gdipmeas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, i32, u32, Va, u32, Va, Va, Va)) -> Result<Reply, End>)]
fn measure_string(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, text, length, font, rect, format, out, fitted, lines): (u32, Va, i32, u32, Va, u32, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipMeasureString";
    if let Some(status) = objects::refused_pointers(ctx, &[out, text, rect]) {
        return Ok(status.reply());
    }
    let Ok(graphics) = objects::held_object::<Graphics>(ctx, API, graphics)? else { return Ok(Status::InvalidParameter.reply()) };
    let Ok(font) = objects::held_object::<Font>(ctx, API, font)? else { return Ok(Status::InvalidParameter.reply()) };
    let format = objects::held_object::<Format>(ctx, API, format)?.unwrap_or_else(|_| Format::shared(Generic::Default));
    if length < TO_THE_END {
        return Ok(Status::OutOfMemory.reply());
    }
    let place = match objects::read_rows::<4>(ctx, API, (rect, 1))? {
        Ok(rows) => rows.first().copied().unwrap_or([0; 4]).map(Real::from_bits),
        Err(reply) => return Ok(reply),
    };
    let units = match read_text(ctx, API, text, length)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let size = match size_text(ctx, API, &units, (font, &format), (graphics.page.dots(), place))? {
        Ok(size) => size,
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
