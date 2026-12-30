//! IDWriteFontFace::GetGlyphRunOutline: 字の並びを読み、輪郭を作って、受け手 (IDWriteGeometrySink) への呼び出しを頼む。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Facing, Pen, Spot, Stroke, figure};
use crate::cases::DwriteCase;
use crate::faces::calls::{FULL, Glyphs, broken, file_of, known_glyph, sized};
use crate::first::Work;
use crate::matching::{BOLD, OBLIQUE};
use crate::real::positive;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 殻への頼み: 書体の表の準備 ([`Work::Table`]) をしてから、受け手 `sink` に線 `strokes` を順に渡して S_OK で返す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// 受け手。
    pub sink: u32,
    /// 渡す線。
    pub strokes: Vec<Stroke>,
}

impl Told {
    /// 呼ぶ前に済ませる準備。
    pub const WORK: Work = Work::Table;
}

impl Ask for Told {
    type Reply = ();
}

/// 頼みが済んだ後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// S_OK を返す。
    Done,
}

/// ゲストの `at` から、`count` 個の、`N` 個ずつの小数を読む。NULL なら `None` の並び。
fn reals<const N: usize>(guest: &mut Guest<'_>, at: Va, count: u32) -> Result<Vec<Option<[f32; N]>>, Halt> {
    if at.get() == 0 {
        return Ok(vec![None; usize::try_from(count).map_err(|_| FULL)?]);
    }
    let bytes = guest.read_vec(at, sized(count, size_of::<[f32; N]>())?)?;
    let words: Vec<f32> = bytes.as_chunks().0.iter().map(|word| f32::from_le_bytes(*word)).collect();
    Ok(words.as_chunks().0.iter().copied().map(Some).collect())
}

/// IDWriteFontFace::GetGlyphRunOutline の引数。
type Args = (ComObject, SingleBits, Va, Va, Va, DataLength, Bool32, Bool32, ComObject);

/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルか、模した太字の書体と横に寝かせた模した斜体の書体か、初めと終わりの点が共に制御点の輪郭。読めない並びは access violation
/// - 後: 字が無ければ何も頼まず S_OK。NULL の番号か受け手、0 より大きくない大きさは E_INVALIDARG。他は字の並びの輪郭の線を頼む @test(tests::a_run_without_a_sink_is_invalid) @test(tests::no_glyphs_draw_nothing) @test(sake::guests dwoutline::the_default_host_matches_windows) @test(sake::guests dwfirstoutline::the_default_host_matches_windows)
fn traced(mut glyphs: Glyphs<'_>, (this, em, indices, advances, offsets, count, sideways, leftward, sink): Args) -> Result<Step<Told, Then>, Halt> {
    let look = glyphs.table.face(this).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))?;
    if sink.0 == 0 || !positive(em.0) || (count.0 != 0 && indices.get() == 0) {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    if count.0 == 0 {
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    let indices: Vec<u16> = glyphs.guest.read_vec(indices, sized(count.0, 2)?)?.as_chunks().0.iter().map(|pair| known_glyph(u16::from_le_bytes(*pair), look.row.glyphs)).collect();
    let advances = reals::<1>(&mut glyphs.guest, advances, count.0)?;
    let offsets = reals::<2>(&mut glyphs.guest, offsets, count.0)?;
    let [unit, ..] = look.row.metrics;
    let simulations = look.simulations();
    let oblique = simulations & OBLIQUE != 0;
    if simulations & BOLD != 0 || oblique && sideways.0 != 0 {
        return Err(Halt::Refused(DwriteCase::SimulatedOutline.into()));
    }
    let mut pen = Pen::new(f32::from_bits(em.0), unit, Facing { sideways: sideways.0 != 0, leftward: leftward.0 != 0 });
    let mut strokes = vec![Stroke::Fill];
    let (file, face) = file_of(glyphs.files, look)?;
    for ((glyph, advance), offset) in indices.into_iter().zip(advances).zip(offsets) {
        let extent = file.extent(face, glyph).ok_or_else(broken)?;
        let spot = Spot { oblique, ..pen.spot(extent, advance.map(|[advance]| advance), offset.absent_default(Absent::Omitted)) };
        for contour in file.design_contours(face, glyph).ok_or_else(broken)? {
            figure(&contour, spot, &mut strokes).ok_or_else(|| Halt::Refused(DwriteCase::LooseContour.into()))?;
        }
    }
    Ok(Step::Ask(Told { sink: sink.0, strokes }, Then::Done))
}

/// IDWriteFontFace::GetGlyphRunOutline。
///
/// 後: 字の並びの輪郭を、受け手の SetFillMode・BeginFigure・AddLines・AddBeziers・EndFigure を順に呼んで渡し、S_OK。
pub struct GetGlyphRunOutline;

impl Operation for GetGlyphRunOutline {
    type Args = Args;
    type State<'a> = Glyphs<'a>;
    type Ask = Told;
    type Next = Then;

    fn start(glyphs: Glyphs<'_>, args: Args) -> Result<Step<Told, Then>, Halt> {
        traced(glyphs, args)
    }

    fn resume(_: Glyphs<'_>, Then::Done: Then, (): ()) -> Result<Step<Told, Then>, Halt> {
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
