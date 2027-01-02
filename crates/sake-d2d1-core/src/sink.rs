//! 道 (ID2D1PathGeometry) の数を読む方法と、口 (ID2D1GeometrySink) に線を足す方法。道の状態の規則は [`sake_vector::path`]。
//!
//! 口の線の方法は、弧の半径と列挙の他は、点の値を確かめずに受ける (NaN と無限大の点も誤りにならない)。

use sake_geom::FillRule;
use sake_vector::figure::{Outline, Piece, Point};
use sake_vector::marks::Flags;
use sake_vector::path::{Counts, Fault, Path, Step};
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::{self, ComObject, DataLength, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::E_INVALIDARG;
use crate::arguments::{drawable, known_fill};
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::places::{Table, word_bytes};

#[cfg(test)]
pub(crate) mod tests;

/// 線の旗 (D2D1_PATH_SEGMENT) の全て。
const SEGMENT_FLAGS: u32 = 3;
/// 図形の最後の始め方 (D2D1_FIGURE_BEGIN_HOLLOW)。
const LAST_BEGIN: u32 = 1;

/// 道と口を番地で引く。
pub trait Paths {
    /// 番地 `at` の道の状態。
    fn path(&self, at: u32) -> Option<&Path>;
    /// 番地 `at` の道の状態を変えるために借りる。
    fn opening(&mut self, at: u32) -> Option<&mut Path>;
    /// 番地 `at` の口の、道の状態と輪郭。
    fn sink(&mut self, at: u32) -> Option<(&mut Path, &mut Outline)>;
}

/// 道の方法の借りる状態。
pub struct Sinks<'a> {
    /// 道と口。
    pub paths: &'a mut dyn Paths,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 誤りの HRESULT。順の誤りは D2DERR_WRONG_STATE、知らない値は E_INVALIDARG。
const fn failure(fault: Fault) -> Answer {
    Answer::new(match fault {
        Fault::State => WRONG_STATE,
        Fault::Argument => E_INVALIDARG,
    })
}

/// 口 `this` の、道の状態と輪郭。
fn opened(paths: &mut dyn Paths, this: ComObject) -> Result<(&mut Path, &mut Outline), Halt> {
    paths.sink(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 口 `this` の呼び出し `step`。道が受ければ、輪郭を `draw` で変える。
fn step(sinks: Sinks<'_>, this: ComObject, step: Step, draw: impl FnOnce(&mut Outline)) -> Result<Answer, Halt> {
    let (path, outline) = opened(sinks.paths, this)?;
    if path.take(step) {
        draw(outline);
    }
    Ok(Answer::new(0))
}

/// 口 `this` に、番地 `at` の `count` 個の `WORDS` 語の記述の線を足す。道が受けなければ番地を読まない。
fn stretch<const WORDS: usize>(mut sinks: Sinks<'_>, this: ComObject, (at, count): (Va, u32), draw: fn(&mut Outline, [Real; WORDS])) -> Result<Answer, Halt> {
    if !opened(sinks.paths, this)?.0.take(Step::Segments(count)) || count == 0 {
        return Ok(Answer::new(0));
    }
    given(&[at])?;
    let size = word_bytes(u32::try_from(WORDS).map_err(|_| refused(D2d1Case::UnmeasuredSupport))?);
    for index in 0..count {
        let place = Va::new(Table { base: at.get(), stride: size }.at(index));
        let read = words::<WORDS>(&mut sinks.guest, place)?;
        draw(opened(sinks.paths, this)?.1, read.map(Real::from_bits));
    }
    Ok(Answer::new(0))
}

/// 二つの数ずつの点。
const fn pair([a, b, c, d]: [Real; 4]) -> [Point; 2] {
    [[a, b], [c, d]]
}

/// 二次の曲線を足す。
fn pull(outline: &mut Outline, points: [Real; 4]) {
    outline.pull(pair(points));
}

/// 線を足す。
fn line(outline: &mut Outline, point: [Real; 2]) {
    outline.add(Piece::Line(point));
}

/// 道 `this` の数から選んだ一つを番地 `out` に書く。道が数を持たなければ書かない。
fn counted(mut sinks: Sinks<'_>, (this, out): (ComObject, Va), pick: fn(Counts) -> u32) -> Result<Answer, Halt> {
    let path = sinks.paths.path(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    match path.counts() {
        Ok(counts) => {
            put(&mut sinks.guest, out, &[pick(counts)])?;
            Ok(Answer::new(0))
        }
        Err(fault) => Ok(failure(fault)),
    }
}

/// ID2D1PathGeometry1::GetSegmentCount。
///
/// # 契約
/// - 拒む: 道でないか、NULL の番地
/// - 後: 口を誤り無く閉じた道なら数を書いて S_OK。他は D2DERR_WRONG_STATE で、出力先を変えない @test(sake_d2d1_core::sink::tests::counts_follow_the_figures) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_segment_count(sinks: Sinks<'_>, call: (ComObject, Va)) -> Result<Answer, Halt> {
    counted(sinks, call, |counts| counts.segments)
}

/// ID2D1PathGeometry1::GetFigureCount。
///
/// # 契約
/// - 拒む: 道でないか、NULL の番地
/// - 後: 口を誤り無く閉じた道なら数を書いて S_OK。他は D2DERR_WRONG_STATE で、出力先を変えない @test(sake_d2d1_core::sink::tests::counts_follow_the_figures) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_figure_count(sinks: Sinks<'_>, call: (ComObject, Va)) -> Result<Answer, Halt> {
    counted(sinks, call, |counts| counts.figures)
}

/// ID2D1GeometrySink::SetFillMode。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: 知らない塗り方なら口が誤りを覚える @test(sake_d2d1_core::sink::tests::faults_are_remembered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn set_fill_mode(sinks: Sinks<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    step(sinks, this, Step::Setting(known_fill(mode.0)), |outline| {
        if let Some(rule) = FillRule::numbered(mode.0) {
            outline.rule = rule;
        }
    })
}

/// ID2D1GeometrySink::SetSegmentFlags。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: 知らない旗があれば口が誤りを覚える @test(sake_d2d1_core::sink::tests::faults_are_remembered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn set_segment_flags(sinks: Sinks<'_>, (this, flags): (ComObject, args::Flags)) -> Result<Answer, Halt> {
    step(sinks, this, Step::Setting(flags.0 & !SEGMENT_FLAGS == 0), |outline| outline.mark = Flags::of(flags.0))
}

/// ID2D1GeometrySink::BeginFigure。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: 図形を始める @test(sake_d2d1_core::sink::tests::counts_follow_the_figures) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn begin_figure(sinks: Sinks<'_>, (this, x, y, begin): (ComObject, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    step(sinks, this, Step::Begin(begin.0 <= LAST_BEGIN), |outline| outline.begin([x, y], begin.0 == 0))
}

/// ID2D1GeometrySink::EndFigure。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: 図形を終える。閉じれば線が一つ増える @test(sake_d2d1_core::sink::tests::counts_follow_the_figures) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn end_figure(sinks: Sinks<'_>, (this, end): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let closed = match end.0 {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    step(sinks, this, Step::End(closed), |outline| outline.end(end.0 == 1))
}

/// ID2D1GeometrySink::AddLine。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: 線を一本足す @test(sake_d2d1_core::sink::tests::counts_follow_the_figures) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn add_line(sinks: Sinks<'_>, (this, x, y): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    step(sinks, this, Step::Segments(1), |outline| line(outline, [x, y]))
}

/// ID2D1GeometrySink::AddLines。
///
/// # 契約
/// - 拒む: 口でないか、受ける線の番地が NULL
/// - 後: `count` 本の線を足す @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn add_lines(sinks: Sinks<'_>, (this, points, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    stretch(sinks, this, (points, count.0), line)
}

/// ID2D1GeometrySink::AddBezier。
///
/// # 契約
/// - 拒む: 口でないか、受ける線の番地が NULL
/// - 後: 曲線を一本足す @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn add_bezier(sinks: Sinks<'_>, (this, curve): (ComObject, Va)) -> Result<Answer, Halt> {
    stretch(sinks, this, (curve, 1), Outline::bend)
}

/// ID2D1GeometrySink::AddBeziers。
///
/// # 契約
/// - 拒む: 口でないか、受ける線の番地が NULL
/// - 後: `count` 本の曲線を足す @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn add_beziers(sinks: Sinks<'_>, (this, curves, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    stretch(sinks, this, (curves, count.0), Outline::bend)
}

/// ID2D1GeometrySink::AddQuadraticBezier。
///
/// # 契約
/// - 拒む: 口でないか、受ける線の番地が NULL
/// - 後: 二次の曲線を一本足す @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn add_quadratic_bezier(sinks: Sinks<'_>, (this, curve): (ComObject, Va)) -> Result<Answer, Halt> {
    stretch(sinks, this, (curve, 1), pull)
}

/// ID2D1GeometrySink::AddQuadraticBeziers。
///
/// # 契約
/// - 拒む: 口でないか、受ける線の番地が NULL
/// - 後: `count` 本の二次の曲線を足す @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dgeom::the_default_host_matches_windows)
pub fn add_quadratic_beziers(sinks: Sinks<'_>, (this, curves, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    stretch(sinks, this, (curves, count.0), pull)
}

/// ID2D1GeometrySink::AddArc。
///
/// # 契約
/// - 拒む: 口でないか、NULL の記述
/// - 後: 弧を一本足す。[`drawable`] でなければ口が誤りを覚える @test(sake_d2d1_core::sink::tests::records_are_read) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn add_arc(mut sinks: Sinks<'_>, (this, arc): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[arc])?;
    let read = words::<7>(&mut sinks.guest, arc)?;
    step(sinks, this, Step::Arc(drawable(read)), |outline| outline.turn(read))
}

/// ID2D1GeometrySink::Close。
///
/// # 契約
/// - 拒む: 口でない
/// - 後: [`Path::close`] の答え @test(sake_d2d1_core::sink::tests::faults_are_remembered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn close(sinks: Sinks<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(match opened(sinks.paths, this)?.0.close() {
        Ok(()) => Answer::new(0),
        Err(fault) => failure(fault),
    })
}
