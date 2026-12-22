//! 書体の実体の輪郭 (IDWriteFontFace::GetGlyphRunOutline): 字の並びの輪郭を、ゲストの IDWriteGeometrySink を呼んで渡す。
//!
//! Windows 実機 (guest/dwoutline.golden の 104 の並びの全ての点) に一致する規則。計算は全て単精度の小数:
//! - 倍率は 大きさ / em の単位。点は倍率を掛けてから字の原点を足す。y は下向き。
//! - TrueType の二次の曲線は三次の曲線にする: 制御点は 端 * ⅓ + 制御点 * ⅔ で、⅔ は最も近い単精度より一つ小さい値。
//! - 輪郭の初めの点が制御点なら、終わりの点から始める。初めの点へ戻る直線は渡さず、戻る曲線は渡す。
//! - 右から左の並びは、送りの分だけ左へ進んでから字を置く。横に寝かせた字は、縦の原点と送り幅の半分を原点に、時計回りに回す。

use super::api::{E_INVALIDARG, works};
use super::cases::DwriteCase;
use super::face::read_glyphs;
use super::first::Work;
use super::held::face_of;
use super::real::positive;
use super::text::read_bytes;
use super::{Dwrite, needs};
use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::gdi32::text::design::Extent;
use crate::win::gdi32::text::ttf::OutlinePoint;
use crate::win::ole32::com::S_OK;

/// 単精度の点 (語のまま)。
type Point = [u32; 2];

/// 受け手の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    /// SetFillMode (D2D1_FILL_MODE_WINDING)。
    Fill,
    /// BeginFigure (D2D1_FIGURE_BEGIN_FILLED)。
    Begin(Point),
    /// AddLines (一つの点)。
    Line(Point),
    /// AddBeziers (一つの曲線)。
    Curve([Point; 3]),
    /// EndFigure (D2D1_FIGURE_END_CLOSED)。
    End,
}

/// 輪郭を渡す途中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sink {
    /// 受け手 (ID2D1SimplifiedGeometrySink)。
    sink: u32,
    /// 残りの呼び出し (次が終わり)。
    rest: Vec<Stroke>,
}

/// 字を置く所: 倍率と原点。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    /// em の単位から大きさへの倍率。
    scale: f32,
    /// 字の原点。
    origin: [f32; 2],
    /// 横に寝かせるなら、縦の原点の高さと送り幅の半分。
    turned: Option<[f32; 2]>,
}

impl Spot {
    /// em の単位の点を置いた所。
    ///
    /// # 契約
    /// - 後: 倍率を掛け、原点を足した点 @test(sake::guests dwoutline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(Self, [f32; 2]) -> [f32; 2])]
    fn place(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [across, down] = match self.turned {
            Some([origin, half]) => [(origin - y) * self.scale, (half - x) * self.scale],
            None => [x * self.scale, -y * self.scale],
        };
        let [left, top] = self.origin;
        [across + left, down + top]
    }
}

/// 端 `end` と二次の制御点 `control` の間の、三次の制御点。
///
/// # 契約
/// - 後: 成分ごとの 端 * ⅓ + 制御点 * ⅔ (⅔ は最も近い単精度より一つ小さい) @test(sake::guests dwoutline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([f32; 2], [f32; 2]) -> [f32; 2])]
fn raised([a, b]: [f32; 2], [c, d]: [f32; 2]) -> [f32; 2] {
    /// ⅓ (最も近い単精度)。
    const THIRD: f32 = f32::from_bits(0x3EAA_AAAB);
    /// ⅔ (最も近い単精度より一つ小さい)。
    const TWO_THIRDS: f32 = f32::from_bits(0x3F2A_AAAA);
    [a * THIRD + c * TWO_THIRDS, b * THIRD + d * TWO_THIRDS]
}

/// 一つの輪郭の呼び出しを `strokes` へ足す。
///
/// # 契約
/// - 拒む: 初めの点も終わりの点も制御点の輪郭なら `None`
/// - 後: 初めの点、直線と三次の曲線、閉じる呼び出し。点の無い輪郭は何も足さない @test(a_contour_becomes_lines_and_curves) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: strokes
///
/// 篩型で絞らない: 点はどの並びでも (順に写すだけ)
#[flux_rs::spec(fn(&[OutlinePoint], Spot, &mut Vec<Stroke>) -> Option<()>)]
fn figure(contour: &[OutlinePoint], spot: Spot, strokes: &mut Vec<Stroke>) -> Option<()> {
    let bits = |point: [f32; 2]| point.map(f32::to_bits);
    let units = |point: &OutlinePoint| [f32::from(point.x), f32::from(point.y)];
    let (Some((first, after)), Some((last, before))) = (contour.split_first(), contour.split_last()) else { return Some(()) };
    let (start, rest) = if first.on {
        (first, after)
    } else if last.on {
        (last, before)
    } else {
        return None;
    };
    let mut from = spot.place(units(start));
    strokes.push(Stroke::Begin(bits(from)));
    let mut bend: Option<[f32; 2]> = None;
    let end = rest.len();
    for (index, point) in rest.iter().chain([start]).enumerate() {
        let next = units(point);
        let Some(control) = bend else {
            if !point.on {
                bend = Some(next);
                continue;
            }
            from = spot.place(next);
            if index < end {
                strokes.push(Stroke::Line(bits(from)));
            }
            continue;
        };
        let to = if point.on {
            bend = None;
            next
        } else {
            bend = Some(next);
            let ([a, b], [c, d]) = (control, next);
            [(a + c) / 2.0, (b + d) / 2.0]
        };
        let (control, to) = (spot.place(control), spot.place(to));
        strokes.push(Stroke::Curve([bits(raised(from, control)), bits(raised(to, control)), bits(to)]));
        from = to;
    }
    strokes.push(Stroke::End);
    Some(())
}

/// 並びの進み。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    /// em の単位から大きさへの倍率。
    scale: f32,
    /// 次の字の横の位置。
    at: f32,
    /// 横に寝かせるか。
    sideways: bool,
    /// 右から左か。
    leftward: bool,
}

impl Pen {
    /// 寸法 `extent` の字を置く所を答え、送り (無ければ字の送り) だけ進む。
    ///
    /// # 契約
    /// - 後: 左から右なら今の位置に横のずれを足した所、右から左なら字の送りと横のずれを引いた所。縦のずれは上向き @test(sake::guests dwoutline::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, Extent, Option<f32>, [f32; 2]) -> Spot)]
    fn spot(&mut self, extent: Extent, advance: Option<f32>, [along, up]: [f32; 2]) -> Spot {
        let natural = f32::from(if self.sideways { extent.height } else { extent.width }) * self.scale;
        let advance = advance.unwrap_or(natural);
        let left = if self.leftward { (self.at - natural) - along } else { self.at + along };
        self.at = if self.leftward { self.at - advance } else { self.at + advance };
        let [_, _, _, high] = extent.bounds;
        let turned = self.sideways.then(|| [f32::from(extent.top) + f32::from(high), f32::from(extent.width) / 2.0]);
        Spot { scale: self.scale, origin: [left, -up], turned }
    }
}

/// ゲストの `at` から、`count` 個の、`N` 個ずつの小数を読む。NULL なら `None` の並び。
///
/// # 契約
/// - 拒む: 数が大きすぎれば `End`
/// - 後: `count` 個の組。読めなければ access violation の答え @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, u32) -> Result<Result<Vec<Option<[f32; N]>>, Reply>, End>)]
fn read_reals<const N: usize>(ctx: &mut Ctx<'_, '_, Dwrite>, at: Va, count: u32) -> Result<Result<Vec<Option<[f32; N]>>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok(vec![None; crate::guest::host_len(count)]));
    }
    let size = crate::guest::host_len(count).checked_mul(N).and_then(|words| words.checked_mul(4)).and_then(crate::guest::len32).ok_or(End::Limit(kome::Resource::Memory))?;
    Ok(read_bytes(ctx, at, size)?.map(|bytes| {
        let words: Vec<f32> = bytes.chunks_exact(4).filter_map(|word| word.try_into().ok().map(f32::from_le_bytes)).collect();
        words.chunks_exact(N).map(|chunk| chunk.try_into().ok()).collect()
    }))
}

/// 受け手の次の方法を呼ぶ。残りが無ければ S_OK で戻る。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`。受け手の仮想関数の表を読めなければ access violation
/// - 後: 残りの初めの呼び出し。続きは、その残り @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 受け手の番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Box<Sink>) -> Result<Reply, End>)]
pub(in crate::win) fn next_stroke(ctx: &mut Ctx<'_, '_, Dwrite>, mut sink: Box<Sink>) -> Result<Reply, End> {
    let Some(stroke) = sink.rest.pop() else { return Ok(Reply::Return(S_OK)) };
    let points = |points: &[Point]| Arg::Block(le_bytes(&points.concat()));
    let (slot, args) = match stroke {
        Stroke::Fill => (3u32, vec![Arg::Value(1)]),
        Stroke::Begin([x, y]) => (5, vec![Arg::Value(x), Arg::Value(y), Arg::Value(0)]),
        Stroke::Line(point) => (6, vec![points(&[point]), Arg::Value(1)]),
        Stroke::Curve(curve) => (7, vec![points(&curve), Arg::Value(1)]),
        Stroke::End => (8, vec![Arg::Value(1)]),
    };
    let table = match ctx.read_or_raise::<u32>(Va::new(sink.sink))? {
        Ok(table) => table,
        Err(reply) => return Ok(reply),
    };
    let target = match ctx.read_or_raise::<u32>(Va::new(table.wrapping_add(slot.wrapping_mul(4))))? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = [Arg::Value(sink.sink)].into_iter().chain(args).collect();
    Ok(Reply::Call(Callback { target, args, then: Then::Sink(sink) }))
}

/// IDWriteFontFace::GetGlyphRunOutline。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルか、初めと終わりの点が共に制御点の輪郭なら `End`。読めない並びは access violation
/// - 後: 字の並びの輪郭を、受け手の SetFillMode・BeginFigure・AddLines・AddBeziers・EndFigure を順に呼んで渡し、S_OK。字が無ければ何も呼ばない。NULL の番号か受け手、0 より大きくない大きさは E_INVALIDARG。書体の表の準備が初めてなら、呼ぶ前に最後のエラーが 0 @test(sake::guests dwoutline::the_default_host_matches_windows) @test(sake::guests dwfirstoutline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, Va, Va, Va, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_glyph_run_outline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, glyphs, advances, offsets, count, sideways, leftward, sink): (u32, u32, Va, Va, Va, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetGlyphRunOutline";
    let look = face_of(ctx, API, this)?.look;
    if sink == 0 || !positive(em) || (count != 0 && glyphs.get() == 0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let glyphs = match read_glyphs(ctx, (glyphs, count), look.row.glyphs)? {
        Ok(glyphs) => glyphs,
        Err(reply) => return Ok(reply),
    };
    let advances = match read_reals::<1>(ctx, advances, count)? {
        Ok(advances) => advances,
        Err(reply) => return Ok(reply),
    };
    let offsets = match read_reals::<2>(ctx, offsets, count)? {
        Ok(offsets) => offsets,
        Err(reply) => return Ok(reply),
    };
    let [unit, ..] = look.row.metrics;
    let mut pen = Pen { scale: f32::from_bits(em) / f32::from(unit), at: 0.0, sideways: sideways != 0, leftward: leftward != 0 };
    let mut strokes = vec![Stroke::Fill];
    let (file, face) = needs::font_file(ctx, API, look)?;
    for ((glyph, advance), offset) in glyphs.into_iter().zip(advances).zip(offsets) {
        let extent = file.extent(face, glyph).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?;
        let spot = pen.spot(extent, advance.map(|[advance]| advance), offset.unwrap_or_default());
        for contour in file.design_contours(face, glyph).ok_or(unsupported(API, DwriteCase::BrokenFontFile))? {
            figure(&contour, spot, &mut strokes).ok_or(unsupported(API, DwriteCase::LooseContour))?;
        }
    }
    strokes.reverse();
    works(ctx, Work::Table)?;
    next_stroke(ctx, Box::new(Sink { sink, rest: strokes }))
}

#[cfg(test)]
mod tests {
    use super::{OutlinePoint, Spot, Stroke, figure};

    /// 直線で戻る輪郭は戻る線を渡さず、制御点から始まる輪郭は終わりの点から始まる。二つ続く制御点は中点を通る。
    #[test]
    fn a_contour_becomes_lines_and_curves() {
        let spot = Spot { scale: 1.0, origin: [0.0, 0.0], turned: None };
        let point = |(x, y, on)| OutlinePoint { x, y, on };
        let drawn = |points: &[(i16, i16, bool)]| {
            let mut strokes = Vec::new();
            figure(&points.iter().copied().map(point).collect::<Vec<_>>(), spot, &mut strokes).map(|()| strokes)
        };
        let at = |x: f32, y: f32| [x.to_bits(), y.to_bits()];
        assert_eq!(drawn(&[(1, 0, true), (3, 0, true), (3, 2, true)]), Some(vec![Stroke::Begin(at(1.0, -0.0)), Stroke::Line(at(3.0, -0.0)), Stroke::Line(at(3.0, -2.0)), Stroke::End]));
        let round = drawn(&[(0, 4, false), (4, 4, false), (4, 0, true)]).unwrap_or_default();
        assert_eq!(round.first(), Some(&Stroke::Begin(at(4.0, -0.0))));
        assert_eq!(round.iter().filter_map(|stroke| if let Stroke::Curve([_, _, to]) = stroke { Some(*to) } else { None }).collect::<Vec<_>>(), [at(2.0, -4.0), at(4.0, -0.0)]);
        assert_eq!(drawn(&[(0, 4, false), (4, 4, false)]), None);
        assert_eq!(drawn(&[]), Some(Vec::new()));
    }
}
