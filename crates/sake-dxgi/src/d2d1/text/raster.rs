//! 読んだ字の並びを、書体から画素の覆いにする。

use sake_d2d1_core::places::{Bearing, Cell, Pen, in_bytes};
use sake_d2d1_core::cleartype::{Counts, Order, Shading, Strength, Weights, sampled_level};
use sake_num::{Absent, OrAbsent as _};
use sake_dwrite_core::gdi::{self, Hinting, Letter};
use sake_dwrite_core::simulate::widening;
use sake_d2d1_core::text::{Advanced, Designed, Grid, bitmapped, designed, origins, pens, placed, runs, same_name};
use sake_font::cleartype::{Dropout, Em, aliased, coverage, gray, toned_coverage};
use sake_font::sysface::{Face, FontFile};
use sake_geom::{Point, Size};
use sake_vector::letters::{Letters, Stamps};
use sake_vector::ramp::Ramp;
use sake_vector::paint::Canvas;
use sake_vector::real::Real;
use crate::d2d1::D2d1;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::draw::stamp;
use super::{BOLD, OBLIQUE, MEASURED_NATURAL, NATURAL_GDI, unmeasured};
use sake_d2d1_core::glyphs::Run;

/// 描く字の書体と置き方。
pub(super) struct Set<'a> {
    pub(super) file: &'a FontFile,
    pub(super) face: &'a Face,
    pub(super) grid: Grid,
    pub(super) ppem: u32,
    pub(super) advanced: Vec<Advanced>,
}

/// 字の並びの書体と、字ごとの送り幅。
///
/// # 契約
/// - 拒む: 回した行列、機械に無いファイル、GDI の測り方の送り幅は `End`
/// - 後: 機械のフォントの面と字ごとの送り幅 @test(sake::guests d2dtext::the_default_host_matches_windows)
pub(super) fn set<'a>(ctx: &'a Ctx<'_, '_, D2d1>, run: &Run, canvas: &Canvas, (name, index): (&[u16], usize)) -> Result<Set<'a>, End> {
    let Ok(grid) = Grid::of(canvas.matrix) else { return Err(unmeasured()) };
    let file = ctx.under().gdi.system.iter().find(|file| file.machine.as_deref().is_some_and(|known| same_name(known, name))).ok_or(unmeasured())?;
    let face = file.faces.get(index).ok_or(unmeasured())?;
    let ppem = grid.ppem(run.em);
    // GDI の測り方 (classic と natural) は、埋め込みのビットマップのある大きさでだけ測った。
    if run.measuring > NATURAL_GDI || (run.measuring != MEASURED_NATURAL && !face.has_strike(ppem)) {
        return Err(unmeasured());
    }
    let mut advanced = Vec::new();
    for (at, &glyph) in run.glyphs.iter().enumerate() {
        let advance = if let Some(given) = &run.advances {
            given.get(at).copied()
        } else {
            let units = face.advances.get(usize::from(glyph)).or(face.advances.last());
            match run.measuring {
                MEASURED_NATURAL => units.map(|&units| {
                    let wider = if run.simulations & BOLD == 0 { 0 } else { widening(face.upm) };
                    designed(Designed { units, wider, per_em: face.upm }, run.em)
                }),
                mode => units.and_then(|&units| compatible(file, face, index, (Glyph { number: glyph, units }, run.em, grid.scale), mode == NATURAL_GDI)),
            }
        };
        let [along, up] = run.offsets.as_ref().and_then(|given| given.get(at).copied()).absent(Absent::Omitted, [Real::ZERO; 2]);
        advanced.push(Advanced { advance: advance.ok_or(unmeasured())?, along, up });
    }
    Ok(Set { file, face, grid, ppem, advanced })
}

/// 送り幅を測るグリフ。
#[derive(Clone, Copy)]
struct Glyph {
    /// 番号。
    number: u16,
    /// em の単位の送り幅。
    units: u16,
}

/// GDI に合わせて測る字の送り幅 (DIP)。`scale` は一つの DIP の画素の数。
///
/// # 契約
/// - 拒む: 命令を実行しないと決まらない字なら `None`
/// - 後: 画素の格子に丸めた送り幅を DIP にした値 @test(sake::guests d2dgditext::the_default_host_matches_windows)
fn compatible(file: &FontFile, face: &Face, index: usize, (glyph, em, scale): (Glyph, Real, Real), natural: bool) -> Option<Real> {
    let grid = gdi::Grid::new(f32::from_bits(em.bits()), f32::from_bits(scale.bits()), 1.0)?;
    let fixed_average = u16::try_from(face.average_width).ok().filter(|_| face.fixed_pitch);
    let ppem = u32::from(grid.ppem());
    // hdmx の書体の自然な測り方は、Direct2D では測っていないので断る。
    let hinting = match gdi::Hinting::of(file, face, index, gdi::Cell { glyph: glyph.number, ppem: grid.ppem() }, natural) {
        Hinting::Instructed { classic, .. } if file.table(index, *b"hdmx").is_some() => Hinting::Instructed { classic, natural: None },
        hinting @ (Hinting::Scaled | Hinting::Instructed { .. }) => hinting,
    };
    let letter = Letter { units: glyph.units, upm: face.upm, fixed_average, hinting, strike: face.has_strike(ppem) };
    gdi::advance(letter, grid, natural).map(|pixels| Real::of(grid.dips(pixels)))
}

/// 字の像の点の長方形 (画素) の全て。
///
/// # 契約
/// - 拒む: ビットマップで描かない大きさと書体、像の無い字は `End`
/// - 後: 字ごとの置き場所に置いた像の点 @test(sake::guests d2dtext::the_default_host_matches_windows)
pub(super) fn dots(set: &Set<'_>, run: &Run) -> Result<Vec<[i32; 4]>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    if run.measuring == MEASURED_NATURAL && !bitmapped(face.behavior(ppem), face.has_strike(ppem)) {
        return Err(unmeasured());
    }
    let strikes = face.bitmaps.and_then(|at| file.strikes.get(at)).ok_or(unmeasured())?;
    let mut rects = Vec::new();
    for (&glyph, [x, y]) in run.glyphs.iter().zip(pens(grid, run.origin, run.right_to_left, advanced)) {
        let image = strikes.dots(ppem, glyph).map_err(|_| unmeasured())?;
        let corner = Pen([x, y]).corner(Bearing { left: i32::from(image.left), top: i32::from(image.top) });
        rects.extend(runs(Size { width: image.width, height: image.height }, Point { x: corner[0], y: corner[1] }, |x, y| image.lit(sake_font::strike::Dot { x, y })));
    }
    Ok(rects)
}

/// 平滑化せずに輪郭で描く字の点の長方形 (画素) の全て。原点はビットマップの字と同じ画素。
///
/// # 契約
/// - 拒む: 走査変換できない字は `End`
/// - 後: 字ごとの置き場所に置いた、輪郭の中の画素 @test(sake::guests d2dgray::the_default_host_matches_windows)
pub(super) fn hard(set: &Set<'_>, run: &Run) -> Result<Vec<[i32; 4]>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    let mut rects = Vec::new();
    for (&glyph, [x, y]) in run.glyphs.iter().zip(pens(grid, run.origin, run.right_to_left, advanced)) {
        let contours = file.contours(face, glyph).ok_or(unmeasured())?;
        for (column, row) in aliased(&contours, em(face, run), ppem).ok_or(unmeasured())? {
            let (column, row) = (i32::try_from(column).map_err(|_| unmeasured())?, i32::try_from(row).map_err(|_| unmeasured())?);
            rects.push(Pen([x, y]).dot(Cell { column, row }));
        }
    }
    Ok(rects)
}

/// 並びの模倣に合わせて、面の輪郭を置く形。
///
/// # 契約
/// - 後: 斜体の模倣の並びは傾ける @test(sake::guests d2doblique::the_default_host_matches_windows)
const fn em(face: &Face, run: &Run) -> Em {
    Em { upm: face.upm, oblique: run.simulations & OBLIQUE != 0 }
}

/// 輪郭の字の滑らかさ。
#[derive(Clone, Copy, Debug)]
pub(super) enum Smoothing {
    /// 三色ごとの濃さ。中間の ClearType の強さがあれば行ごとに混ぜる。
    ClearType(Option<Strength>),
    /// 字の色 (赤・緑・青、0 から 1) を持つ、一つの濃さ。
    Gray([Real; 3]),
}

/// 輪郭で描く字の画素の位置と、赤・緑・青の濃さ (灰色は三色同じ)。字の順。
///
/// # 契約
/// - 拒む: 走査変換できない字は `End`
/// - 後: 字ごとの置き場所の画素の濃さ @test(sake::guests d2dtextbig::the_default_host_matches_windows) @test(sake::guests d2dgray::the_default_host_matches_windows)
fn lit(set: &Set<'_>, run: &Run, smoothing: Smoothing) -> Result<Vec<([i64; 2], [u8; 3])>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    let mut found = Vec::new();
    for (&glyph, at) in run.glyphs.iter().zip(origins(run.origin, run.right_to_left, advanced)) {
        let contours = file.contours(face, glyph).ok_or(unmeasured())?;
        let (corner, dots) = if let Smoothing::Gray(_) = smoothing {
            let (corner, [right, down]) = grid.sampled(at, Size { width: 4, height: 4 });
            let image = gray(&contours, em(face, run), ppem, sake_font::cleartype::Offset { right: i64::from(right), down: i64::from(down) }).ok_or(unmeasured())?;
            (corner, image.into_iter().map(|(at, count)| (at, [sampled_level(count); 3])).collect::<Vec<_>>())
        } else {
            let (corner, [right, down]) = grid.sample(at);
            let offset = sake_font::cleartype::Offset { right: i64::from(right), down: i64::from(down) };
            let image = match smoothing {
                Smoothing::ClearType(Some(strength)) => toned_coverage(&contours, em(face, run), Dropout::Off, ppem, offset, |[red, green, blue]| strength.mix(Counts { red, green, blue })),
                Smoothing::ClearType(None) | Smoothing::Gray(_) => coverage(&contours, em(face, run), Dropout::Off, ppem, offset),
            };
            let image = image.ok_or(unmeasured())?;
            (corner, image.lit())
        };
        let [column, row] = corner;
        found.extend(placed(Point { x: column, y: row }, dots).into_iter().map(|((across, down), levels)| ([across, down], levels)));
    }
    Ok(found)
}

/// 一色のブラシの、輪郭で描く字の画素。字の順に重ねる。
///
/// # 契約
/// - 拒む: [`lit`] の拒むもの
/// - 後: 切り抜きの範囲の中の、字ごとの濃さの重み @test(sake::guests d2dtextbig::the_default_host_matches_windows)
pub(super) fn outlined(set: &Set<'_>, run: &Run, canvas: &Canvas, (weights, order, smoothing): (&Weights, Order, Smoothing)) -> Result<Letters, End> {
    let mut letters = match smoothing {
        Smoothing::ClearType(_) => Letters::new(weights.ink()),
        // 灰色の滑らかさは、色を 8 ビットに丸めずに混ぜる。
        Smoothing::Gray(color) => Letters::unrounded(in_bytes(color)),
    };
    for (at, levels) in lit(set, run, smoothing)? {
        letters.add(canvas.area, at.into(), weights.weigh(levels, order));
    }
    Ok(letters)
}

/// グラデーションのブラシの色 `ramp` の、輪郭で描く字の画素。字の順に重ねる。
///
/// # 契約
/// - 拒む: [`lit`] の拒むもの
/// - 後: 切り抜きの範囲の中の、画素ごとの色を字の濃さで重ねる値 @test(sake::guests d2dgradtext::the_default_host_matches_windows)
pub(super) fn gradient(set: &Set<'_>, run: &Run, canvas: &Canvas, (ramp, shading): (&Ramp, Shading)) -> Result<Stamps, End> {
    let mut stamps = Stamps::default();
    let smoothing = if shading == Shading::Gray { Smoothing::Gray([Real::ZERO; 3]) } else { Smoothing::ClearType(None) };
    for (at, levels) in lit(set, run, smoothing)? {
        stamp(&mut stamps, canvas.area, (ramp, shading), (at, levels));
    }
    Ok(stamps)
}
