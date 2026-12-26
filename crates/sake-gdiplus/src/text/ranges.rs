//! `GdipMeasureCharacterRanges`。並べ方の字の範囲が占める所を、領域にする (guest/gdiprange.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, GpFont, GpFormat, GpGraphics};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::ranges::{Piece, Row, pieces, span};
use sake_vector::real::Real;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use sake_gdiplus_rules::grid::first_pixel;
use crate::format::counted;
use crate::objects;
use crate::region::Region;
use crate::status::{Answer, Status};
use crate::text::{NO_CLIP, order_of, set_text};

/// 字の範囲を測る関数。
pub static APIS: [Api; 1] = [api!(Gdiplus, "GdipMeasureCharacterRanges", measure_character_ranges)];

const API: &str = "GdipMeasureCharacterRanges";

/// 行の長方形 `found` の領域。長さは画素で受けて、`dots` で描く先の単位に戻す。`clip` は画素の [左, 上, 右, 下]。
///
/// # 契約
/// - 後: 切り取らず、行の初めから始まる一つの長方形は、丸めない境。他は画素の境へ切り上げて切り取り、画素の無い長方形は含まない @test(sake::guests gdiprange::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも
fn region(found: &[Piece], clip: Option<[i32; 4]>, dots: Real) -> Region {
    let rect = |[left, top, right, bottom]: [Real; 4]| [left / dots, top / dots, (right - left) / dots, (bottom - top) / dots];
    if let (None, [piece]) = (clip, found)
        && piece.leads
    {
        return Region::Rects(vec![rect(piece.ends)]);
    }
    let rects = found.iter().filter_map(|piece| {
        let [mut left, mut top, mut right, mut bottom] = piece.ends.map(first_pixel);
        if let Some([x0, y0, x1, y1]) = clip {
            (left, top, right, bottom) = (left.max(x0), top.max(y0), right.min(x1), bottom.min(y1));
        }
        (left < right && top < bottom).then(|| rect([left, top, right, bottom].map(Real::from_int)))
    });
    Region::Rects(rects.collect())
}

/// `GdipMeasureCharacterRanges(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 領域の数, 領域の並び)`。
///
/// # 契約
/// - 拒む: [`order_of`] と [`set_text`] と [`Text::rows`](crate::text::Text) の拒むもの、傾けるか太らせる字なら `DecoratedText`
/// - 後: 起きていなければ GdiplusNotInitialized。描く先・文章・フォント・長方形・並べ方・並びのどれかが NULL か、領域の数が範囲の数より少ないか、
///   文章が空なら InvalidParameter で何も変えない。他は範囲の順に領域を書き換え、文章の外に出る範囲の領域は空にして InvalidParameter。
///   余る領域は変えない @test(sake::guests gdiprange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を書き換える途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, DataLength, Va)) -> Result<Reply, End>)]
fn measure_character_ranges(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, text, length, font, rect, format, count, regions): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, DataLength, Va)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_pointers(ctx, &[text, rect, regions]) {
        return Ok(status.reply());
    }
    if format.0 == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (graphics_held, mut order) = match order_of(ctx, API, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if !graphics_held.placing().is_identity() {
        return Err(unsupported(API, GdiplusCase::TransformedDrawing));
    }
    order.laid = true;
    let (dots, rect, font) = (order.dots, order.rect, order.font);
    let format = order.format.clone();
    let ranges = &format.ranges;
    if order.units.is_empty() || counted(count.0.cast_signed()) < ranges.len() {
        return Ok(Status::InvalidParameter.reply());
    }
    if ranges.is_empty() {
        return Ok(Status::Ok.reply());
    }
    let length = order.units.len();
    let rows = set_text(ctx, API, &order, |text, size, setting| {
        if font.is_decorated(text.font.1) {
            return Err(GdiplusCase::DecoratedText);
        }
        text.rows(size, setting, dots)
    })?;
    let rows: Vec<Row> = match rows {
        Ok(rows) => rows.absent_default(Absent::Empty),
        Err(status) => return Ok(status.reply()),
    };
    let clip = (format.flags & NO_CLIP == 0).then(|| {
        let [left, top, width, height] = rect.map(|value| value * dots);
        [left, top, left + width, top + height].map(first_pixel)
    });
    let handles = match objects::read_rows::<1>(ctx, API, (regions, ranges.len()))? {
        Ok(handles) => handles,
        Err(reply) => return Ok(reply),
    };
    for (&[first, many], [handle]) in ranges.iter().zip(handles) {
        let found = span(first, many, length);
        let made = found.map(|range| region(&pieces(&rows, range), clip, dots)).absent_with(Absent::Empty, || Region::Rects(Vec::new()));
        let Ok(held) = objects::held_mut::<Region>(ctx, API, handle)? else { return Ok(Status::InvalidParameter.reply()) };
        *held = made;
        if found.is_none() {
            return Ok(Status::InvalidParameter.reply());
        }
    }
    Ok(Status::Ok.reply())
}
