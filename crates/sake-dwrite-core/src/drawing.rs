//! 文字のレイアウトを描く (IDWriteTextLayout::Draw): 描き手 (IDWriteTextRenderer) の方法を順に呼ぶ。
//!
//! 決まりは Windows 実機 (guest/dwdraw.golden) で測った:
//! - IDWriteTextRenderer1 の照会、IsPixelSnappingDisabled、画素に揃えるなら GetPixelsPerDip と GetCurrentTransform、全ての行の DrawGlyphRun、
//!   DrawUnderline、DrawStrikethrough の順。
//! - 揃え方の三つの問い合わせの失敗は、そこで止まって Draw の答えになる。描く呼び出しの失敗は続きを変えない。
//! - 字と下線の基線と、下線の基線からのずれは画素に揃え、取り消し線は揃えない。
//! - 照会で IDWriteTextRenderer1 のポインタを受けたら、照会の答えの値に依らず (guest/dwdraw1.golden)、描く呼び出しをそのポインタの向き (0 度) も
//!   渡す版にして、終わりにそのポインタを放す。揃え方の三つの問い合わせは、渡された描き手へのまま。

mod ink;
mod painted;
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use crate::cases::DwriteCase;
use crate::compose::{Composed, composed};
use crate::layout::measured::GET_METRICS;
use crate::layout::state::{Compatible, Layout};
use crate::measuring::{Measurer, Passed, Then, Want};
use crate::sign::flattened;
use crate::snap::Grid;
use ink::{Ink, Paint, Stroke, looks, strokes};
pub(crate) use ink::placements;
pub use ink::{Placement, Stood};
use painted::painted;

/// IDWriteTextRenderer1 の IID (d3e0e934-22a0-427e-aae4-7d9574b59db1)。
const NEWER_RENDERER: [u32; 4] = [0xD3E0_E934, 0x427E_22A0, 0x957D_E4AA, 0xB19D_B574];

/// DWRITE_GLYPH_ORIENTATION_ANGLE_0_DEGREES。
const UPRIGHT: u32 = 0;

/// S_OK。
const S_OK: u32 = 0;
/// IUnknown::Release の仮想関数の番号。
const RELEASE: u32 = 2;

/// 描き手の答えを待っている呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Asking {
    /// IDWriteTextRenderer1 の照会。
    Newer,
    /// 画素に揃えないかの問い合わせ。
    Snapping,
    /// 1 DIP の画素の数の問い合わせ。
    Pixels,
    /// 変換の問い合わせ。値は 1 DIP の画素の数の語。
    Transform(u32),
    /// 描く呼び出し。揃えるなら画素の並び。
    Painting(Option<Grid>),
}

/// 方法を呼ぶ描き手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Renderer {
    /// 渡された IDWriteTextRenderer。
    Given(u32),
    /// 照会で受けた IDWriteTextRenderer1 と、渡された描き手。描き終えたら前者を放す。
    Newer(u32, u32),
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
    renderer: Renderer,
    /// 描き手へ渡す、描く側の値。
    context: u32,
    /// 待っている呼び出し。
    asking: Asking,
    /// 残りの描く呼び出し (終わりから)。
    rest: Vec<Paint>,
    /// 引数の指す中身を置いた区画。
    shelf: Va,
    /// 描く間だけ持つ書体の実体。
    faces: Vec<u32>,
    /// 描き手へ渡す DWRITE_MEASURING_MODE。
    measuring: u32,
}

/// 描き手の、`drawing` の待っている方法を呼ぶ。描く呼び出しの残りが無ければ、借りたものを返して S_OK。
fn ask(mut drawing: Drawing) -> Step<Want, Then> {
    let asked = |size: usize| vec![Passed::Value(drawing.context), Passed::Block(vec![0; size])];
    let (slot, args) = match drawing.asking {
        Asking::Newer => (0, vec![Passed::Block(words(&NEWER_RENDERER)), Passed::Block(vec![0; 4])]),
        Asking::Snapping => (3, asked(4)),
        Asking::Pixels => (5, asked(4)),
        Asking::Transform(_) => (4, asked(24)),
        Asking::Painting(grid) => match drawing.rest.pop() {
            Some(Paint { stroke: Stroke::Measure(object), .. }) => {
                let want = Want::Call { object, slot: GET_METRICS, args: vec![Passed::Block(vec![0; 16])] };
                return Step::Ask(want, Then::Painting(Box::new(drawing)));
            }
            Some(paint) => painted(&paint, grid, &drawing),
            None => return ended(drawing, S_OK),
        },
    };
    let object = drawing.renderer.object(drawing.asking);
    Step::Ask(Want::Call { object, slot, args }, Then::Painting(Box::new(drawing)))
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 描き終えた `drawing` の借りたものを返してから、`answer` で戻る。
fn ended(drawing: Drawing, answer: u32) -> Step<Want, Then> {
    let release = match drawing.renderer {
        Renderer::Given(_) => None,
        Renderer::Newer(object, _) => Some(object),
    };
    Step::Ask(Want::Return { faces: drawing.faces, shelf: drawing.shelf.get() }, Then::Returned { answer, release })
}

/// 借りたものを返した後、受けた IDWriteTextRenderer1 があれば放して、`answer` で戻る。
pub(crate) const fn returned(answer: u32, release: Option<u32>) -> Step<Want, Then> {
    match release {
        Some(object) => Step::Ask(Want::Call { object, slot: RELEASE, args: Vec::new() }, Then::Released(answer)),
        None => Step::Done(Answer::new(answer)),
    }
}

/// 描き手の答えの後の進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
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
pub(crate) fn step(asking: Asking, result: u32, words: &[u32]) -> Option<Next> {
    let failed = result.cast_signed() < 0;
    Some(match asking {
        Asking::Newer => match *words.last()? {
            0 => Next::Ask(Asking::Snapping),
            newer => Next::Newer(newer),
        },
        Asking::Painting(_) => Next::Ask(asking),
        Asking::Snapping | Asking::Pixels | Asking::Transform(_) if failed => Next::Stop,
        Asking::Snapping if *words.first()? != 0 => Next::Ask(Asking::Painting(None)),
        Asking::Snapping => Next::Ask(Asking::Pixels),
        Asking::Pixels => Next::Ask(Asking::Transform(*words.first()?)),
        Asking::Transform(pixels) => Next::Ask(Asking::Painting(Some(Grid { pixels, matrix: *words.first_chunk()? }))),
    })
}

/// 描き手の答え `result` と、引数の中身 `contents` を受けて、次の方法を呼ぶ。
pub(crate) fn answered(mut drawing: Drawing, result: u32, contents: &[Vec<u8>]) -> Result<Step<Want, Then>, Halt> {
    let words: Vec<u32> = contents.concat().as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    drawing.asking = match step(drawing.asking, result, &words).ok_or_else(|| Halt::Refused(DwriteCase::Unmeasured.into()))? {
        Next::Ask(asking) => asking,
        Next::Stop => return Ok(ended(drawing, result)),
        Next::Newer(newer) => {
            drawing.renderer = Renderer::Newer(newer, drawing.renderer.object(Asking::Newer));
            Asking::Snapping
        }
    };
    Ok(ask(drawing))
}

/// レイアウトの DWRITE_MEASURING_MODE: 自然な測り方は 0、GDI に合わせたレイアウトは classic が 1 で自然な測り方が 2。
const fn measuring_mode(compatible: Option<Compatible>) -> u32 {
    match compatible {
        None => 0,
        Some(Compatible { natural: false, .. }) => 1,
        Some(Compatible { natural: true, .. }) => 2,
    }
}

/// 描き始める前の途中: 書体の実体と区画を揃える。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Painting {
    /// レイアウト。
    this: u32,
    /// 描き手へ渡す値。
    context: u32,
    /// 描き手。
    renderer: u32,
    /// 原点の単精度の語。
    origin: [u32; 2],
    /// 作った書体の実体 (組んだ順の書体ごと)。
    faces: Vec<u32>,
}

/// レイアウト `this` を組む。向きの食い違いは `Err` のその失敗。
fn placed(measurer: &Measurer<'_>, this: u32) -> Result<Result<(Layout, Composed), u32>, Halt> {
    let (layout, sign) = crate::measuring::subject_of(measurer.table, this)?;
    let layout = layout.clone();
    Ok(composed(&measurer.setting(), &layout)?.map(|composed| (layout, if sign { flattened(composed) } else { composed })))
}

/// 測り終えたレイアウトを描き始める: 書体の実体を一つずつ頼み、区画を頼み、描き手を呼ぶ。
///
/// # 契約
/// - 拒む: レイアウトでないポインタと、組めないレイアウト
/// - 後: 向きの食い違いはその失敗。他は現れる書体の順の実体を頼む @test(sake::guests dwdraw::the_default_host_matches_windows) @test(sake::guests dwdraw1::the_default_host_matches_windows)
pub(crate) fn begin(measurer: Measurer<'_>, (this, context, renderer, origin): (u32, u32, u32, [u32; 2])) -> Result<Step<Want, Then>, Halt> {
    faced(&measurer, Painting { this, context, renderer, origin, faces: Vec::new() })
}

/// 次の書体の実体を頼む。揃えば区画を頼む。
fn faced(measurer: &Measurer<'_>, painting: Painting) -> Result<Step<Want, Then>, Halt> {
    let (layout, composed) = match placed(measurer, painting.this)? {
        Ok(placed) => placed,
        Err(failed) => return Ok(Step::Done(Answer::new(failed))),
    };
    let looks = looks(&composed);
    if let Some(look) = looks.get(painting.faces.len()) {
        return Ok(Step::Ask(Want::Face { factory: layout.factory, look: *look }, Then::Facing(Box::new(painting))));
    }
    let Ink { shelf, .. } = inked(&painting, &layout, &composed)?;
    let size = shelf.size().ok_or(Halt::Exhausted(kome::Resource::BackingBytes))?.max(4);
    Ok(Step::Ask(Want::Surface { size }, Then::Shelved(Box::new(painting))))
}

/// 描く呼び出しの並びと区画。
fn inked(painting: &Painting, layout: &Layout, composed: &Composed) -> Result<Ink, Halt> {
    let faces: Vec<_> = looks(composed).into_iter().zip(painting.faces.iter().copied()).collect();
    strokes((layout, composed), painting.origin.map(f32::from_bits), &faces)
}

/// 書体の実体 `face` ができた後。
pub(crate) fn face_made(measurer: Measurer<'_>, mut painting: Painting, face: u32) -> Result<Step<Want, Then>, Halt> {
    painting.faces.push(face);
    faced(&measurer, painting)
}

/// 区画 `shelf` ができた後: 中身を書いて、描き手を呼び始める。
pub(crate) fn shelved(mut measurer: Measurer<'_>, painting: Painting, shelf: u32) -> Result<Step<Want, Then>, Halt> {
    let (layout, composed) = match placed(&measurer, painting.this)? {
        Ok(placed) => placed,
        Err(failed) => return Ok(Step::Done(Answer::new(failed))),
    };
    let Ink { mut paints, shelf: held } = inked(&painting, &layout, &composed)?;
    measurer.guest.write(Va::new(shelf), &held.based(shelf))?;
    paints.reverse();
    let measuring = measuring_mode(layout.compatible);
    let Painting { context, renderer, faces, .. } = painting;
    Ok(ask(Drawing { renderer: Renderer::Given(renderer), context, asking: Asking::Newer, rest: paints, shelf: Va::new(shelf), faces, measuring }))
}
