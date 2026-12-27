//! 書体の実体の輪郭 (IDWriteFontFace::GetGlyphRunOutline): 字の並びの輪郭を、ゲストの IDWriteGeometrySink を呼んで渡す。
//!
//! 点の計算は `sake_dwrite_core::outline`。ここはゲストの引数を読み、受け手を呼ぶ。


use sake_dwrite_core::matching::{BOLD, OBLIQUE};
use sake_dwrite_core::outline::Spot;
use sake::win::series::{Method, methods};
use sake_num::{Absent, OrAbsent as _};
use sake_dwrite_core::outline::{Facing, Pen, Point, Stroke, figure};
use super::api::{E_INVALIDARG, works};
use super::cases::DwriteCase;
use super::face::read_glyphs;
use super::first::Work;
use super::held::face_at;
use super::real::positive;
use super::text::read_items;
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, DataLength, SingleBits};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

/// ゲストの `at` から、`count` 個の、`N` 個ずつの小数を読む。NULL なら `None` の並び。
///
/// # 契約
/// - 拒む: 数が大きすぎれば `End`
/// - 後: `count` 個の組。読めなければ access violation の答え @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, u32) -> Result<Result<Vec<Option<[f32; N]>>, Reply>, End>)]
fn read_reals<const N: usize>(ctx: &mut Ctx<'_, '_, Dwrite>, at: Va, count: u32) -> Result<Result<Vec<Option<[f32; N]>>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok(vec![None; host_len(count)]));
    }
    Ok(read_items(ctx, at, (count, size_of::<[f32; N]>()))?.map(|bytes| {
        let words: Vec<f32> = bytes.as_chunks().0.iter().map(|word| f32::from_le_bytes(*word)).collect();
        words.as_chunks().0.iter().copied().map(Some).collect()
    }))
}

/// 受け手 `sink` の、輪郭の線 `stroke` を渡す方法の呼び出し。
///
/// # 契約
/// - 後: 塗り方・図形の始め・直線・曲線・図形の終わりの方法。点は中身で渡す @test(sake::guests dwoutline::the_default_host_matches_windows)
fn told(sink: u32, stroke: &Stroke) -> Method {
    let points = |points: &[Point]| Arg::Block(le_bytes(&points.concat()));
    let (slot, args) = match stroke {
        Stroke::Fill => (3, vec![Arg::Value(1)]),
        Stroke::Begin([x, y]) => (5, vec![Arg::Value(*x), Arg::Value(*y), Arg::Value(0)]),
        Stroke::Line(point) => (6, vec![points(&[*point]), Arg::Value(1)]),
        Stroke::Curve(curve) => (7, vec![points(curve), Arg::Value(1)]),
        Stroke::End => (8, vec![Arg::Value(1)]),
    };
    Method::new(ComObject(sink), slot, args)
}

/// IDWriteFontFace::GetGlyphRunOutline。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルか、初めと終わりの点が共に制御点の輪郭なら `End`。読めない並びは access violation
/// - 後: 字の並びの輪郭を、受け手の SetFillMode・BeginFigure・AddLines・AddBeziers・EndFigure を順に呼んで渡し、S_OK。字が無ければ何も呼ばない。NULL の番号か受け手、0 より大きくない大きさは E_INVALIDARG。書体の表の準備が初めてなら、呼ぶ前に最後のエラーが 0 @test(sake::guests dwoutline::the_default_host_matches_windows) @test(sake::guests dwfirstoutline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, Va, Va, Va, DataLength, Bool32, Bool32, ComObject)) -> Result<Reply, End>)]
pub(super) fn get_glyph_run_outline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, glyphs, advances, offsets, count, sideways, leftward, sink): (ComObject, SingleBits, Va, Va, Va, DataLength, Bool32, Bool32, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetGlyphRunOutline";
    let look = face_at(ctx, API, this.0)?.look;
    if sink.0 == 0 || !positive(em.0) || (count.0 != 0 && glyphs.get() == 0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count.0 == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let glyphs = match read_glyphs(ctx, (glyphs, count.0), look.row.glyphs)? {
        Ok(glyphs) => glyphs,
        Err(reply) => return Ok(reply),
    };
    let advances = match read_reals::<1>(ctx, advances, count.0)? {
        Ok(advances) => advances,
        Err(reply) => return Ok(reply),
    };
    let offsets = match read_reals::<2>(ctx, offsets, count.0)? {
        Ok(offsets) => offsets,
        Err(reply) => return Ok(reply),
    };
    let [unit, ..] = look.row.metrics;
    let simulations = look.simulations();
    let oblique = simulations & OBLIQUE != 0;
    if simulations & BOLD != 0 || oblique && sideways.0 != 0 {
        return Err(unsupported(API, DwriteCase::SimulatedOutline));
    }
    let mut pen = Pen::new(f32::from_bits(em.0), unit, Facing { sideways: sideways.0 != 0, leftward: leftward.0 != 0 });
    let mut strokes = vec![Stroke::Fill];
    let (file, face) = needs::font_file(ctx, API, look)?;
    for ((glyph, advance), offset) in glyphs.into_iter().zip(advances).zip(offsets) {
        let extent = file.extent(face, glyph).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?;
        let spot = Spot { oblique, ..pen.spot(extent, advance.map(|[advance]| advance), offset.absent_default(Absent::Omitted)) };
        for contour in file.design_contours(face, glyph).ok_or(unsupported(API, DwriteCase::BrokenFontFile))? {
            figure(&contour, spot, &mut strokes).ok_or(unsupported(API, DwriteCase::LooseContour))?;
        }
    }
    works(ctx, Work::Table)?;
    methods(ctx, strokes.iter().map(|stroke| told(sink.0, stroke)).collect(), S_OK)
}
