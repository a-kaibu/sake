//! 文字のレイアウトを描く (IDWriteTextLayout::Draw): 描き手 (IDWriteTextRenderer) の方法を順に呼ぶ。
//!
//! 決まりは Windows 実機 (guest/dwdraw.golden) で測った:
//! - IDWriteTextRenderer1 の照会、IsPixelSnappingDisabled、画素に揃えるなら GetPixelsPerDip と GetCurrentTransform、全ての行の DrawGlyphRun、
//!   DrawUnderline、DrawStrikethrough の順。
//! - 揃え方の三つの問い合わせの失敗は、そこで止まって Draw の答えになる。描く呼び出しの失敗は続きを変えない。
//! - 字と下線の基線と、下線の基線からのずれは画素に揃え、取り消し線は揃えない。
//! - 照会で IDWriteTextRenderer1 のポインタを受けたら、照会の答えの値に依らず (guest/dwdraw1.golden)、描く呼び出しをそのポインタの向き (0 度) も
//!   渡す版にして、終わりにそのポインタを放す。揃え方の三つの問い合わせは、渡された描き手へのまま。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::args::{ComObject, SingleBits};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{Method, methods};
use sake::win::{leaf, state};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use sake_dwrite_core::ink::lifted;
use super::api::E_INVALIDARG;
use super::compose::composed;
use super::layout::state::Compatible;
use super::measuring::{Asked, answer};
use super::font::faced;
use super::held::dropped;
use super::ink::{Ink, Line, Paint, Stroke, looks, strokes};
use super::layout::measured::GET_METRICS;
use super::layout::snap::Grid;
use super::textlayout::layout_at;
use super::{Dwrite, Next};

/// 関数の名前。
const API: &str = "IDWriteTextLayout::Draw";

/// IDWriteTextRenderer1 の IID (d3e0e934-22a0-427e-aae4-7d9574b59db1)。
const NEWER_RENDERER: [u32; 4] = [0xD3E0_E934, 0x427E_22A0, 0x957D_E4AA, 0xB19D_B574];

/// DWRITE_GLYPH_ORIENTATION_ANGLE_0_DEGREES。
const UPRIGHT: u32 = 0;

/// 描き手の答えを待っている呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Asking {
    /// IDWriteTextRenderer1 の照会。
    #[save(1)]
    Newer,
    /// 画素に揃えないかの問い合わせ。
    #[save(2)]
    Snapping,
    /// 1 DIP の画素の数の問い合わせ。
    #[save(3)]
    Pixels,
    /// 変換の問い合わせ。値は 1 DIP の画素の数の語。
    #[save(4)]
    Transform(#[save(1)] u32),
    /// 描く呼び出し。揃えるなら画素の並び。
    #[save(5)]
    Painting(#[save(1)] Option<Grid>),
}

/// 方法を呼ぶ描き手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Renderer {
    /// 渡された IDWriteTextRenderer。
    #[save(1)]
    Given(#[save(1)] u32),
    /// 照会で受けた IDWriteTextRenderer1 と、渡された描き手。描き終えたら前者を放す。
    #[save(2)]
    Newer(#[save(1)] u32, #[save(2)] u32),
}

impl Renderer {
    /// `asking` の方法を呼ぶゲストのオブジェクト: 描く呼び出しは受けた IDWriteTextRenderer1、揃え方の問い合わせは渡された描き手。
    const fn object(self, asking: Asking) -> u32 {
        match (self, asking) {
            (Self::Given(object), _) | (Self::Newer(_, object), Asking::Newer | Asking::Snapping | Asking::Pixels | Asking::Transform(_)) | (Self::Newer(object, _), Asking::Painting(_)) => object,
        }
    }
}

/// 描いている途中のレイアウト。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Drawing {
    /// 描き手。
    #[save(1)]
    renderer: Renderer,
    /// 描き手へ渡す、描く側の値。
    #[save(2)]
    context: u32,
    /// 待っている呼び出し。
    #[save(3)]
    asking: Asking,
    /// 残りの描く呼び出し (終わりから)。
    #[save(4)]
    rest: Vec<Paint>,
    /// 引数の指す中身を置いた区画。
    #[save(5)]
    shelf: Va,
    /// 描く間だけ持つ書体の実体。
    #[save(6)]
    faces: Vec<u32>,
    /// 描き手へ渡す DWRITE_MEASURING_MODE。
    #[save(7, absent = 0)]
    measuring: u32,
}

/// 描き手の、`drawing` の待っている方法を呼ぶ。描く呼び出しの残りが無ければ、借りたものを返して S_OK。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Drawing) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, Dwrite>, mut drawing: Drawing) -> Result<Reply, End> {
    let asked = |size: usize| vec![Arg::Value(drawing.context), Arg::Block(vec![0; size])];
    let (slot, args) = match drawing.asking {
        Asking::Newer => (0, vec![Arg::Block(le_bytes(&NEWER_RENDERER)), Arg::Block(vec![0; 4])]),
        Asking::Snapping => (3, asked(4)),
        Asking::Pixels => (5, asked(4)),
        Asking::Transform(_) => (4, asked(24)),
        Asking::Painting(grid) => match drawing.rest.pop() {
            Some(Paint { stroke: Stroke::Measure(object), .. }) => return measuring(ctx, drawing, object),
            Some(paint) => painted(&paint, grid, &drawing),
            None => return ended(ctx, drawing, S_OK),
        },
    };
    let object = drawing.renderer.object(drawing.asking);
    let target = match ctx.method_at(ComObject(object), slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = core::iter::once(Arg::Value(object)).chain(args).collect();
    Ok(leaf::call(ctx, target, args, &Next::Drawing(Box::new(drawing))))
}

/// 行の中のオブジェクトの GetMetrics を呼ぶ。答えは使わずに続きを描く。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Drawing, u32) -> Result<Reply, End>)]
fn measuring(ctx: &mut Ctx<'_, '_, Dwrite>, drawing: Drawing, object: u32) -> Result<Reply, End> {
    let target = match ctx.method_at(ComObject(object), GET_METRICS)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    Ok(leaf::call(ctx, target, vec![Arg::Value(object), Arg::Block(vec![0; 16])], &Next::Drawing(Box::new(drawing))))
}

/// 描く呼び出し `paint` の、描き手の仮想関数の番号と、描き手の後の引数。画素に揃える値は `grid` に揃える。
fn painted(paint: &Paint, grid: Option<Grid>, drawing: &Drawing) -> (u32, Vec<Arg>) {
    let [x, y] = paint.at;
    let level = |y: f32| grid.map(|grid| grid.snapped(y)).absent(Absent::Omitted, y);
    let ([given, newer], y, own) = match paint.stroke {
        Stroke::Glyphs(glyphs) => ([6, 10], level(y), vec![Arg::Value(drawing.measuring), Arg::Value(glyphs.run.based(drawing.shelf.get())), Arg::Value(glyphs.about.based(drawing.shelf.get()))]),
        Stroke::Under(Line { width, thickness, offset, turned }, height, locale) => {
            let offset = grid.map(|grid| grid.sunk(offset)).absent(Absent::Omitted, offset);
            let [width, thickness, offset, height] = [width, thickness, offset, height].map(f32::to_bits);
            ([7, 11], level(y), vec![Arg::Block(le_bytes(&[width, thickness, offset, height, u32::from(turned), 0, locale.based(drawing.shelf.get()), drawing.measuring]))])
        }
        Stroke::Inline(object, rise) => ([9, 13], lifted([x, level(y)], rise), vec![Arg::Value(object), Arg::Value(0), Arg::Value(0)]),
        Stroke::Measure(_) => ([9, 13], y, Vec::new()),
        Stroke::Strike(Line { width, thickness, offset, turned }) => {
            let [width, thickness, offset] = [width, thickness, offset].map(f32::to_bits);
            ([8, 12], y, vec![Arg::Block(le_bytes(&[width, thickness, offset, u32::from(turned), 0, 0, drawing.measuring]))])
        }
    };
    let mut args = vec![Arg::Value(drawing.context), Arg::Value(x.to_bits()), Arg::Value(y.to_bits())];
    let slot = match drawing.renderer {
        Renderer::Given(_) => given,
        Renderer::Newer(..) => {
            args.push(Arg::Value(UPRIGHT));
            newer
        }
    };
    args.extend(own);
    args.push(Arg::Value(paint.effect));
    (slot, args)
}

/// 描き終えた `drawing` の借りたものを返し、`answer` で戻る。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Drawing, u32) -> Result<Reply, End>)]
fn ended(ctx: &mut Ctx<'_, '_, Dwrite>, drawing: Drawing, answer: u32) -> Result<Reply, End> {
    for face in drawing.faces {
        dropped(ctx, API, face)?;
    }
    ctx.free_pages(drawing.shelf)?;
    match drawing.renderer {
        Renderer::Given(_) => Ok(Reply::Return(answer)),
        Renderer::Newer(object, _) => methods(ctx, vec![Method::release(object)], answer),
    }
}

/// 描き手の答えの後の進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// 次の方法を呼ぶ。
    Ask(Asking),
    /// 描き手の失敗を Draw の答えにして終わる。
    Stop,
    /// 描き手が渡した IDWriteTextRenderer1 で続ける。
    Newer(u32),
}

/// `asking` の答え `result` と、書き込まれた後の引数の中身の語 `words` の後の進み方。問い合わせの答えに足りなければ `None`。
///
/// 照会は受けたポインタが NULL かだけで分かれ、揃え方の三つの問い合わせの失敗は終わり、揃えないか変換まで聞けば描く呼び出しへ進む。描く呼び出しは
/// 答えに依らず続く @kani(dwrite_draw_steps)
pub(super) fn step(asking: Asking, result: u32, words: &[u32]) -> Option<Step> {
    let failed = result.cast_signed() < 0;
    Some(match asking {
        Asking::Newer => match *words.last()? {
            0 => Step::Ask(Asking::Snapping),
            newer => Step::Newer(newer),
        },
        Asking::Painting(_) => Step::Ask(asking),
        Asking::Snapping | Asking::Pixels | Asking::Transform(_) if failed => Step::Stop,
        Asking::Snapping if *words.first()? != 0 => Step::Ask(Asking::Painting(None)),
        Asking::Snapping => Step::Ask(Asking::Pixels),
        Asking::Pixels => Step::Ask(Asking::Transform(*words.first()?)),
        Asking::Transform(pixels) => Step::Ask(Asking::Painting(Some(Grid { pixels, matrix: *words.first_chunk()? }))),
    })
}

/// 描き手の答え `result` と、引数の中身 `contents` を受けて、次の方法を呼ぶ。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Drawing, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Dwrite>, mut drawing: Drawing, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let words: Vec<u32> = contents.concat().as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    drawing.asking = match step(drawing.asking, result, &words).ok_or(state("描き手の答え"))? {
        Step::Ask(asking) => asking,
        Step::Stop => return ended(ctx, drawing, result),
        Step::Newer(newer) => {
            drawing.renderer = Renderer::Newer(newer, drawing.renderer.object(Asking::Newer));
            Asking::Snapping
        }
    };
    ask(ctx, drawing)
}

/// IDWriteTextLayout::Draw: NULL の描き手は E_INVALIDARG。他は行の中のオブジェクトを測ってから [`painted_layout`] で描く。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, ComObject, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Dwrite>, (this, context, renderer, x, y): (ComObject, Va, ComObject, SingleBits, SingleBits)) -> Result<Reply, End> {
    layout_at(ctx, API, this.0)?;
    if renderer.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    answer(ctx, Asked::Draw { this: this.0, context: context.get(), renderer: renderer.0, origin: [x.0, y.0] })
}

/// レイアウトの DWRITE_MEASURING_MODE: 自然な測り方は 0、GDI に合わせたレイアウトは classic が 1 で自然な測り方が 2。
const fn measuring_mode(compatible: Option<Compatible>) -> u32 {
    match compatible {
        None => 0,
        Some(Compatible { natural: false, .. }) => 1,
        Some(Compatible { natural: true, .. }) => 2,
    }
}

/// 描き手の方法を [`ask`] で順に呼ぶ。向きの食い違いはその失敗。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, u32, u32, u32, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn painted_layout(ctx: &mut Ctx<'_, '_, Dwrite>, this: u32, context: u32, renderer: u32, origin: [u32; 2]) -> Result<Reply, End> {
    let layout = layout_at(ctx, API, this)?.clone();
    let composed = match composed(ctx, API, &layout)? {
        Ok(composed) => composed,
        Err(failed) => return Ok(Reply::Return(failed)),
    };
    let mut faces = Vec::new();
    for look in looks(&composed) {
        faces.push((look, faced(ctx, API, layout.factory, look)?));
    }
    let Ink { mut paints, shelf } = strokes((&layout, &composed), origin.map(f32::from_bits), &faces)?;
    let base = ctx.surface_memory(shelf.size().ok_or(End::Limit(kome::Resource::BackingBytes))?.max(4))?;
    if let Err(reply) = ctx.write_or_raise(base, &shelf.based(base.get()))? {
        return Ok(reply);
    }
    paints.reverse();
    let faces = faces.into_iter().map(|(_, face)| face).collect();
    let measuring = measuring_mode(layout.compatible);
    ask(ctx, Drawing { renderer: Renderer::Given(renderer), context, asking: Asking::Newer, rest: paints, shelf: base, faces, measuring })
}
