//! GDI+ の文章を描く関数。
//!
//! 字の位置は二つの決め方がある。命令を実行しない白黒 (SingleBitPerPixel) と 16 の標本 (AntiAlias) は、測った幅の位置を画素か画素の 1/4 に
//! 丸めて置く。他は、同じ種類の字の並び ([`scripts`](super::scripts)) ごとに始まりを画素に丸め、命令の決めた送り幅を、測った幅に合わせて
//! 詰めるか広げて ([`spread`](super::spread)) 足していく。等幅の書体だけは、字ごとに測った位置を画素に丸める。
//!
//! 行への割り付けと線は `layout`、描く図形は `figure`、字の位置と送り幅は `spacing` に置く。

use sake_gdiplus_rules::page::Shift;
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, GpBrush, GpFont, GpFormat, GpGraphics};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake_gdi32::text::letter::{Depth, FINE, POINT, Row as Strip, Sized, Stamp};
use crate::Gdiplus;
use crate::brush::Brush;
use crate::objects::{self};
use crate::paint::print;
use sake_gdiplus_core::paint::print::Print;
use crate::status::{Answer, Status};
use sake_gdiplus_rules::text::fit::{self, clipped};
use crate::text::{Hint, NO_CLIP, Order, Sign, MARK, Text, order_of, set_text};
use sake_vector::real::Real;
use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::text::copied::misread;
use sake_gdiplus_rules::ranges::Row;

mod figure;
mod layout;
mod spacing;

/// 文章を描く関数。
pub static APIS: [Api; 1] = [api!(Gdiplus, "GdipDrawString", draw_string)];

/// 白黒の字の画素を描いて測った em の画素の数の最大。
const LARGEST: u32 = 300;
/// 灰色の字の形の描き方が Windows と合う em の画素の数の最大。これより大きい字は Windows が別の描き方にする (guest/gdiplarge.golden)。
const LARGEST_GRAY: u32 = 99;
/// ClearType の字の形の描き方が Windows と合う em の画素の数の最大 (guest/gdiplarge.golden)。
const LARGEST_COLOR: u32 = 100;
/// 画素を測ってある字の大きさの下の端。em が 1.5 画素より小さい字を、Windows は大きさによらない形と位置で描き、その決め方は測っていない。
const SMALLEST: u32 = 2;

/// gdi32 の墨の端の数え方と、詰め方の計算の数え方は同じ。
const _: () = assert!(POINT == fit::POINTS_PER_PIXEL);
/// 6。余白と、詰めた空白の一番狭い幅は em の 1/6。
const SIXTH: i32 = 6;
/// PANOSE の bProportion の、等幅 (PAN_PROP_MONOSPACED)。
const MONOSPACED: u8 = 9;
/// アクセス キーの下線を引く (HotkeyPrefixShow)。
const SHOWS_HOTKEY: u32 = 1;

/// [`SIXTH`] の実数。
const SIXTHS: Real = Real::from_bits(0x40c0_0000);

/// 字の形と位置の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    /// 命令を実行しない白黒を、測った幅の位置に。
    Bare,
    /// 16 の標本を、測った幅の位置に。
    Fine,
    /// 三色を、測った幅の位置に。
    Split,
    /// 白黒を、命令の決めた送り幅で。
    Solid,
    /// 16 の標本を、命令の決めた送り幅で。
    Gray,
    /// 三色を、命令の決めた送り幅で。
    Color,
}

impl Style {
    /// 文字の滑らかさ `hint` の、描く大きさ `sized` での決め方。`declared` は描く先の倍率を掛ける前の大きさ、`fixed` は等幅の書体か。
    ///
    /// # 契約
    /// - 後: AntiAliasGridFit は、描く先の倍率を掛ける前の大きさで書体が灰色のなめらかさを断れば白黒。ClearTypeGridFit は、埋め込みのビットマップのある大きさなら白黒。SystemDefault は、字を滑らかにしない CI の Windows の設定のとおり SingleBitPerPixelGridFit と同じ。
    ///   等幅の書体の字は、埋め込みのビットマップと白黒の他は、画素より細かい測った幅の位置に置く @test(sake::guests gdipstr::the_default_host_matches_windows, sake::guests gdipsc::the_default_host_matches_windows)
    fn of(hint: Hint, sized: &Sized<'_>, declared: &Sized<'_>, fixed: bool) -> Style {
        match hint {
            Hint::Solid => Style::Solid,
            Hint::Bare => Style::Bare,
            Hint::Fitted if declared.stays_solid() => Style::Solid,
            Hint::Fitted if !fixed => Style::Gray,
            Hint::Fitted | Hint::Fine => Style::Fine,
            Hint::Color if sized.has_strike() => Style::Solid,
            Hint::Color if fixed => Style::Split,
            Hint::Color => Style::Color,
        }
    }

    /// 命令の決めた送り幅で並べる字の位置の、1 画素を分ける数。
    ///
    /// # 契約
    /// - 後: 形が持つ標本の細かさ @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Style) -> i32{v: 1 <= v && v <= 6})]
    const fn parts(self) -> i32 {
        match self {
            Style::Bare | Style::Solid => 1,
            Style::Fine | Style::Gray => FINE,
            Style::Split | Style::Color => SIXTH,
        }
    }
}

/// SourceCopy の下で、白黒の一字の覆いの行 `rows` (同じ幅の箱) を Windows の書く画素に直したもの。
///
/// # 契約
/// - 後: 塗る画素は [`misread`] の画素 @test(sake::guests gdipmodet::the_default_host_matches_windows)
fn copied(rows: Vec<Strip>) -> Vec<Strip> {
    let covered: Vec<Vec<bool>> = rows.iter().map(|row| row.depths.iter().map(|depth| *depth != Depth::Of16(0)).collect()).collect();
    let paint = |set: bool| if set { Depth::Whole } else { Depth::Of16(0) };
    rows.into_iter().zip(misread(&covered)).map(|(row, read)| Strip { depths: read.into_iter().map(paint).collect(), ..row }).collect()
}

/// 置いた一字。
#[derive(Clone, Copy, Debug)]
struct Spot {
    /// 文章の中の番号。
    at: usize,
    /// グリフ。
    glyph: u16,
    /// 測った位置の x (画素)。
    x: Real,
    /// 測った幅。単位は測り方の細かさ。
    width: i64,
    /// 字の間を広げない測った幅。単位は同じ。
    untracked: i64,
}

/// 一つの行の中の、同じ種類の字の並び。
#[derive(Debug)]
struct Run {
    /// 始まりの x (画素)。
    start: Real,
    /// 線を引く、始めからの字の数と、その終わりの x (画素)。無ければ線を引かない。
    ruled: Option<(usize, Real)>,
    /// 字。印とタブは無い。
    spots: Vec<Spot>,
    /// 行の初めの並びか。
    first: bool,
    /// 行の終わりの空白の前の、終わりの並びか。後ろにタブがあれば偽。
    last: bool,
}

/// 置いた一行。
struct Line {
    /// 字の範囲を測る行の上の端と、字の番号ごとの境。
    row: Option<Row>,
    /// 基線の y (画素)。
    base: Real,
    /// 字の並び (前から順)。
    runs: Vec<Run>,
}

/// 置いた文章。行は、字を足すだけの測り方なら一つ。
enum Lines {
    /// 字を足すだけの一行。
    Single(Line),
    /// 行に割り付けた行。
    Stacked(Vec<Line>),
}

impl Text<'_> {

}

impl Lines {
    /// 全ての行。
    const fn each(&self) -> &[Line] {
        match self {
            Lines::Single(line) => std::slice::from_ref(line),
            Lines::Stacked(lines) => lines.as_slice(),
        }
    }
}

/// 一つの文章で使う、画素の境に置く字の形。
struct Molds<'a> {
    /// 書体の大きさ。
    sized: Sized<'a>,
    /// 16 の標本の形を下へずらす、画素の 1/[`FINE`] の数。
    down: i64,
    /// 送り幅の大きさ。
    paced: Sized<'a>,
    /// 形の決め方。
    style: Style,
    /// グリフごとの、作った形。
    held: BTreeMap<(u16, i64), Stamp>,
}

impl Molds<'_> {
    /// グリフ `glyph` の形。
    ///
    /// # 契約
    /// - 拒む: 読めないか測っていない形の字なら `UndrawableLetter`
    /// - 後: [`Style`] の決める形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&mut Self, (u16, i64)) -> Result<&Stamp, GdiplusCase>)]
    fn stamp(&mut self, (glyph, right): (u16, i64)) -> Result<&Stamp, GdiplusCase> {
        let stamp = self.held.entry((glyph, right)).or_try_insert_with(|| {
            let (style, down) = (self.style, self.down);
            let made = |sized: &Sized<'_>| {
                let stamp = match style {
                    Style::Gray => sized.gray(glyph, sake_geom::Point { x: right, y: down }),
                    Style::Split | Style::Color => sized.colored(glyph, right),
                    Style::Bare | Style::Fine | Style::Solid => sized.solid(glyph),
                };
                stamp.ok_or(GdiplusCase::UndrawableLetter)
            };
            let mut stamp = made(&self.sized)?;
            if self.paced.ppem != self.sized.ppem {
                stamp.step = made(&self.paced)?.step;
            }
            Ok(stamp)
        })?;
        Ok(stamp)
    }
}

/// `GdipDrawString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`set_text`] と [`Text::drawn`] と [`print`] の拒むもの、太らせる字か傾ける字で描き方が実測と合わないものなら `DecoratedText`、
///   アクセス キーの下線を、送り幅の一定でない書体・手前に寄せない文章・`&&` のある文章に引くなら `UnderlinedHotkey`、一色でない筆で描く先に変換があれば `TransformedDrawing`
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・筆のどれかが NULL なら InvalidParameter、長さが -1 より小さければ OutOfMemory で、
///   どれも何も描かない。並べ方が NULL なら既定の並べ方。他は文章を描いた [`print`] の答え @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, GpBrush)) -> Result<Reply, End>)]
fn draw_string(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, text, length, font, rect, format, brush): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, GpBrush)) -> Result<Reply, End> {
    const API: &str = "GdipDrawString";
    if let Some(status) = objects::refused_pointers(ctx, &[text, rect]) {
        return Ok(status.reply());
    }
    let Ok(brush) = objects::held_object::<Brush>(ctx, API, brush.0)? else { return Ok(Status::InvalidParameter.reply()) };
    let (graphics, mut order) = match order_of(ctx, API, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    // SourceCopy の下では、システムの決める字と ClearType は描けない (guest/gdipmodeb.golden)
    let compose = Compose::of(graphics.mode);
    if compose == Compose::Copy && matches!(graphics.hint, 0 | 5) {
        return Ok(Status::InvalidParameter.reply());
    }
    // 画素で整数になる移動は長方形の左上に足すのと同じ (guest/gdipshift.golden)。端数のある移動は丸めが違う。
    if let Some((zoom, shift)) = graphics.placing().uniform() {
        let shift = Shift { zoom, by: shift };
        if !shift.whole_pixels(graphics.page.dots()) {
            return Err(unsupported(API, GdiplusCase::TransformedDrawing));
        }
        order.rect = shift.moved(order.rect);
    }
    let Order { dots, rect, .. } = order;
    let (hotkey, flags, align) = (order.format.hotkey, order.format.flags, order.format.align);
    let drawn = set_text(ctx, API, &order, |text, size, setting| {
        // 送り幅の一定でない書体、手前に寄せない文章、`&&` のある文章の下線は、Windows と合っていない
        if hotkey == SHOWS_HOTKEY && text.signs.contains(&Sign::Mark) && (!text.is_fixed() || align != 0 || text.signs.windows(2).any(|pair| pair == [Sign::Mark, Sign::Plain(MARK)])) {
            return Err(GdiplusCase::UnderlinedHotkey);
        }
        text.drawn(size, setting, dots, compose)
    })?;
    let figure = match drawn {
        Ok(Some(figure)) => figure,
        Ok(None) => return Ok(Status::Ok.reply()),
        Err(status) => return Ok(status.reply()),
    };
    // 一色でない筆の下地は変換に従う。塗りと同じに、変換のある描く先では断る
    if !graphics.placing().is_identity() && !matches!(brush, Brush::Solid { .. }) {
        return Err(unsupported(API, GdiplusCase::TransformedDrawing));
    }
    let clip = if flags & NO_CLIP == 0 { clipped(PerUnit(dots).scaled(rect)) } else { [None; 2] };
    print(ctx, API, &graphics, &Print { figure, brush, clip })
}
