//! 文章の三つの関数。

use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::format::Format;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::page::Shift;
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::ranges::{Asked, Row, pieces, span};
use sake_gdiplus_rules::region::Region;
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::text::fit::clipped;
use sake_gdiplus_rules::text::measure::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{DataLength, GpBrush, GpFont, GpFormat, GpGraphics};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::order::{order_of, refused, set_text};
use super::ranges::region;
use super::{Hint, MARK, NO_CLIP, Order, Sign};
use crate::cases::GdiplusCase;
use crate::font::family::Family;
use crate::font::typeface::Font;
use crate::format::calls::counted;
use crate::image::sole::{self, Job, Waiting};
use crate::objects::{answer, held, held_mut, refused as refused_pointers, rows};
use crate::paint::Drawn;
use crate::paint::print::{Print, print};

/// アクセス キーの下線を引く並べ方の番号 (HotkeyPrefixShow)。
const SHOWS_HOTKEY: u32 = 1;

/// 文章の関数の借りる状態。
pub struct State<'a> {
    /// 描く関数の状態。
    pub paint: crate::paint::State<'a>,
    /// フォントの表。
    pub fonts: &'a BTreeMap<u32, Font>,
    /// 並べ方の表。
    pub formats: &'a BTreeMap<u32, Format>,
    /// 族の表。
    pub families: &'a mut BTreeMap<u32, Family>,
    /// 初めの文章で決まった、既定の滑らかさの意味。
    pub system_hint: &'a mut Option<Hint>,
    /// 領域の表。
    pub regions: &'a mut BTreeMap<u32, Region>,
}

/// 状態 `status` の答えで、最後のエラーを `error` にする。
const fn told(status: Status, error: Option<WinError>) -> Answer {
    let mut told = answer(status);
    told.error = error;
    told
}

/// `GdipMeasureString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 大きさの出力先, 字の数の出力先, 行の数の出力先)`。
///
/// # 契約
/// - 拒む: [`held`] と [`set_text`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・大きさの出力先のどれかが NULL なら InvalidParameter、長さが -1 より小さければ
///   OutOfMemory で、どれも何も書かない。並べ方が NULL なら既定の並べ方。他は大きさと、NULL でない出力先へ入った字と行の数を書いて Ok @test(sake::guests gdipmeas::the_default_host_matches_windows)
pub fn measure_string(mut state: State<'_>, (graphics, text, length, font, rect, format, out, fitted, lines): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, Va, Va, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused_pointers(state.paint.image.running, &[out, text, rect]) {
        return Ok(answer(status));
    }
    let order = match order_of(&mut state, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok((_, order)) => order,
        Err(status) => return Ok(answer(status)),
    };
    let set = set_text(&mut state, &order, |_, size, _| Ok(size))?;
    let size = match set.taken {
        Ok(size) => size.absent(Absent::Empty, Size::NONE),
        Err(status) => return Ok(told(status, set.error)),
    };
    let guest = &mut state.paint.image.guest;
    guest.write(out, size.bounds.map(|bound| bound.bits().to_le_bytes()).as_flattened())?;
    for (out, count) in [(fitted, size.letters), (lines, size.lines)] {
        let count = u32::try_from(count).map_err(|_| refused(GdiplusCase::OversizedText))?;
        if out.get() != 0 {
            guest.write(out, &count.to_le_bytes())?;
        }
    }
    Ok(told(Status::Ok, set.error))
}

/// `GdipMeasureCharacterRanges(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 領域の数, 領域の並び)`。
///
/// # 契約
/// - 拒む: [`order_of`] と [`set_text`] と [`Text::rows`](crate::text::Text) の拒むもの、傾けるか太らせる字なら `DecoratedText`
/// - 後: 起きていなければ GdiplusNotInitialized。描く先・文章・フォント・長方形・並べ方・並びのどれかが NULL か、領域の数が範囲の数より少ないか、
///   文章が空なら InvalidParameter で何も変えない。他は範囲の順に領域を書き換え、文章の外に出る範囲の領域は空にして InvalidParameter。
///   余る領域は変えない @test(sake::guests gdiprange::the_default_host_matches_windows)
pub fn measure_character_ranges(mut state: State<'_>, (graphics, text, length, font, rect, format, count, regions): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, DataLength, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused_pointers(state.paint.image.running, &[text, rect, regions]) {
        return Ok(answer(status));
    }
    if format.0 == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (graphics_held, mut order) = match order_of(&mut state, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(status) => return Ok(answer(status)),
    };
    if !graphics_held.placing().is_identity() {
        return Err(refused(GdiplusCase::TransformedDrawing));
    }
    order.laid = true;
    let (dots, rect, font) = (order.dots, order.rect, order.font);
    let format = order.format.clone();
    let ranges = &format.ranges;
    if order.units.is_empty() || counted(count) < ranges.len() {
        return Ok(answer(Status::InvalidParameter));
    }
    if ranges.is_empty() {
        return Ok(answer(Status::Ok));
    }
    let length = order.units.len();
    let set = set_text(&mut state, &order, |text, size, setting| {
        if font.is_decorated(text.font.1) {
            return Err(GdiplusCase::DecoratedText);
        }
        text.rows(size, setting, dots)
    })?;
    let found_rows: Vec<Row> = match set.taken {
        Ok(found) => found.absent_default(Absent::Empty),
        Err(status) => return Ok(told(status, set.error)),
    };
    let clip = (format.flags & NO_CLIP == 0).then(|| PerUnit(dots).pixel_ends(rect));
    let handles = rows::<1>(&mut state.paint.image.guest, regions, ranges.len())?;
    for (&[first, many], [handle]) in ranges.iter().zip(handles) {
        let found = span(Asked { first, count: many }, length);
        let made = found.clone().map(|range| region(&pieces(&found_rows, range), clip, dots)).absent_with(Absent::Empty, || Region::Rects(Vec::new()));
        let Ok(held) = held_mut(state.regions, handle)? else { return Ok(told(Status::InvalidParameter, set.error)) };
        *held = made;
        if found.is_none() {
            return Ok(told(Status::InvalidParameter, set.error));
        }
    }
    Ok(told(Status::Ok, set.error))
}

/// `GdipDrawString` の引数。
type Drawing = (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, GpBrush);

/// 画素の確保を待つ文章。引数は描き直しに使う。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Again {
    waiting: Waiting,
    graphics: u32,
    text: Va,
    length: u32,
    font: u32,
    rect: Va,
    format: u32,
    brush: u32,
    error: Option<WinError>,
}

/// 文章を描いた結果と、最後のエラーに入れる値。
struct Printed {
    drawn: Drawn,
    error: Option<WinError>,
}

/// 文章を置いて描く。
fn written(state: &mut State<'_>, (graphics, text, length, font, rect, format, brush): Drawing) -> Result<Printed, Halt> {
    let done = |status| Ok(Printed { drawn: Drawn::Done(status), error: None });
    if let Some(status) = refused_pointers(state.paint.image.running, &[text, rect]) {
        return done(status);
    }
    let Ok(brush) = held(state.paint.brushes, brush.0)? else { return done(Status::InvalidParameter) };
    let brush = brush.clone();
    let (graphics, mut order): (Graphics, Order) = match order_of(state, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(status) => return done(status),
    };
    // SourceCopy の下では、システムの決める字と ClearType は描けない (guest/gdipmodeb.golden)
    let compose = Compose::of(graphics.mode);
    if compose == Compose::Copy && matches!(graphics.hint, 0 | 5) {
        return done(Status::InvalidParameter);
    }
    // 画素で整数になる移動は長方形の左上に足すのと同じ (guest/gdipshift.golden)。端数のある移動は丸めが違う。
    if let Some((zoom, shift)) = graphics.placing().uniform() {
        let shift = Shift { zoom, by: shift };
        if !shift.whole_pixels(graphics.page.dots()) {
            return Err(refused(GdiplusCase::TransformedDrawing));
        }
        order.rect = shift.moved(order.rect);
    }
    let Order { dots, rect, .. } = order;
    let (hotkey, flags, align) = (order.format.hotkey, order.format.flags, order.format.align);
    let set = set_text(state, &order, |text, size, setting| {
        // 送り幅の一定でない書体、手前に寄せない文章、`&&` のある文章の下線は、Windows と合っていない
        if hotkey == SHOWS_HOTKEY && text.signs.contains(&Sign::Mark) && (!text.is_fixed() || align != 0 || text.signs.windows(2).any(|pair| pair == [Sign::Mark, Sign::Plain(MARK)])) {
            return Err(GdiplusCase::UnderlinedHotkey);
        }
        text.drawn(size, setting, dots, compose)
    })?;
    let error = set.error;
    let figure = match set.taken {
        Ok(Some(figure)) => figure,
        Ok(None) => return Ok(Printed { drawn: Drawn::Done(Status::Ok), error }),
        Err(status) => return Ok(Printed { drawn: Drawn::Done(status), error }),
    };
    // 一色でない筆の下地は変換に従う。塗りと同じに、変換のある描く先では断る
    if !graphics.placing().is_identity() && !matches!(brush, Brush::Solid { .. }) {
        return Err(refused(GdiplusCase::TransformedDrawing));
    }
    let clip = if flags & NO_CLIP == 0 { clipped(PerUnit(dots).scaled(rect)) } else { [None; 2] };
    Ok(Printed { drawn: print(&mut state.paint, &graphics, &Print { figure, brush, clip })?, error })
}

/// 描き、分けるものがあれば画素の確保を頼む。`before` は前に決まった最後のエラーの値。
fn settle(mut state: State<'_>, args: Drawing, before: Option<WinError>) -> Result<Step<Allocate, Again>, Halt> {
    let printed = written(&mut state, args)?;
    let error = printed.error.or(before);
    Ok(match printed.drawn {
        Drawn::Done(status) => Step::Done(told(status, error)),
        Drawn::Split(image) => match sole::begin(state.paint.image, image, Job::Split)? {
            Step::Ask(ask, waiting) => {
                let (graphics, text, length, font, rect, format, brush) = args;
                Step::Ask(ask, Again { waiting, graphics: graphics.0, text, length: length.0, font: font.0, rect, format: format.0, brush: brush.0, error })
            }
            Step::Done(mut answered) => {
                answered.error = answered.error.or(error);
                Step::Done(answered)
            }
        },
    })
}

/// `GdipDrawString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 筆)`。
///
/// # 契約
/// - 拒む: [`held`] と [`set_text`] と [`print`] の拒むもの、太らせる字か傾ける字で描き方が実測と合わないものなら `DecoratedText`、
///   アクセス キーの下線を、送り幅の一定でない書体・手前に寄せない文章・`&&` のある文章に引くなら `UnderlinedHotkey`、一色でない筆で描く先に変換があれば `TransformedDrawing`
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・筆のどれかが NULL なら InvalidParameter、長さが -1 より小さければ OutOfMemory で、
///   どれも何も描かない。並べ方が NULL なら既定の並べ方。他は文章を描いた [`print`] の答え @test(sake::guests gdipstr::the_default_host_matches_windows)
pub struct DrawString;

impl Operation for DrawString {
    type Args = Drawing;
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Again;

    fn start(state: Self::State<'_>, args: Self::Args) -> Result<Step<Self::Ask, Self::Next>, Halt> {
        settle(state, args, None)
    }

    fn resume(mut state: Self::State<'_>, next: Self::Next, reply: Option<Vec<u32>>) -> Result<Step<Self::Ask, Self::Next>, Halt> {
        let Again { waiting, graphics, text, length, font, rect, format, brush, error } = next;
        let args = (GpGraphics(graphics), text, DataLength(length), GpFont(font), rect, GpFormat(format), GpBrush(brush));
        match sole::finish(state.paint.image.reborrow(), waiting, reply)? {
            Step::Done(answered) if answered == answer(Status::Ok) => settle(state, args, error),
            Step::Done(mut answered) => {
                answered.error = answered.error.or(error);
                Ok(Step::Done(answered))
            }
            Step::Ask(ask, waiting) => Ok(Step::Ask(ask, Again { waiting, graphics, text, length, font, rect, format, brush, error })),
        }
    }
}
