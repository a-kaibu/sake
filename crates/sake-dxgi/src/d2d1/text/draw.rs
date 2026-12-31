//! 字の覆いを描く命令にする。

use sake_d2d1_core::places::Opacity;
use sake_d2d1_core::cleartype::{Mode, Rendering, Shading, Weights};
use sake_geom::Point;
use sake_vector::image::Area;
use sake_vector::letters::Stamps;
use sake_vector::ramp::Ramp;
use sake_vector::paint::Canvas;
use sake_vector::queue::Step as Draw;
use sake_vector::real::Real;
use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use crate::d2d1::draw::{gradient_ink, inked, paint};
use crate::d2d1::object::{Thing, thing};
use crate::d2d1::form::IGNORED;
use crate::d2d1::target::target;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use super::raster::{Smoothing, dots, gradient, hard, outlined, set};
use super::{ALIASED, API, BOLD, CLEARTYPE, GRAYSCALE, MEASURED_NATURAL, unmeasured};
use sake_d2d1_core::text::{MOST_EMBOLDENED, emboldened};
use sake_d2d1_core::glyphs::Run;

/// 面の番号まで分かった字の並びを、描く命令にする。
///
/// # 契約
/// - 拒む: 単色でも線形グラデーションでもないブラシと、[`set`]・[`dots`]・[`outlined`]・[`gradient`] の拒むもの。輪郭で描く字は、灰色か印字の滑らかさ、透けを使う描画先も
/// - 後: 点か字の画素の全てを一度に塗る命令が、溜めた命令の終わりにある。画素が無ければ変わらない @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, &[u16], usize) -> Result<Reply, End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, name: &[u16], index: usize) -> Result<Reply, End> {
    let solid = match thing(ctx.dll(), API, run.brush)?.1 {
        Thing::Solid(solid) => Some(*solid),
        Thing::Linear(_) | Thing::Radial(_) => None,
        Thing::Target(_) | Thing::Bitmap(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => return Err(unmeasured()),
    };
    let held = target(ctx.dll(), API, run.target)?;
    // レイヤーの中の字は、透けを持つ面の滑らかさが分かっていない。
    if held.queue.layered() {
        return Err(unsupported(API, D2d1Case::UnmeasuredLayer));
    }
    let canvas = held.canvas();
    let set = set(ctx, run, &canvas, (name, index))?;
    let Rendering { tuning, order, mode, strength } = Rendering::read(&run.read).ok_or(unmeasured())?;
    // GDI の測り方は、埋め込みのビットマップのある大きさでは、滑らかにせずビットマップの点を塗る。
    let outlines = run.measuring == MEASURED_NATURAL && set.face.draws_plain_outlines(set.ppem);
    // 模倣は、描画の設定を持たない描画先の一色のブラシで、丸めない送り幅でだけ測った。太字は平滑化しない 48 画素までの字だけ、斜体だけの模倣は
    // 輪郭で描く大きさだけを測った。
    let bold = run.simulations & BOLD != 0;
    let measured = if bold { held.state.text == ALIASED && set.ppem <= MOST_EMBOLDENED && (outlines || run.simulations == BOLD) } else { outlines };
    if run.simulations != 0 && (!measured || solid.is_none() || run.params != 0 || run.measuring != MEASURED_NATURAL) {
        return Err(unmeasured());
    }
    // NATURAL_SYMMETRIC を埋め込みのビットマップのある大きさで描く画素は、合わせ方を測っていない。
    // ALIASED・GDI_CLASSIC・GDI_NATURAL・NATURAL の輪郭の大きさは、命令で整える形を測っていない。
    if (mode == Mode::Symmetric && !outlines) || (mode == Mode::Hinted && outlines) {
        return Err(unmeasured());
    }
    if outlines {
        // ClearType は、透けを見ない描画先の、既定か ClearType の滑らかさでだけ測った。
        if held.format.alpha != IGNORED {
            return Err(unmeasured());
        }
        let Some(solid) = solid else {
            let shading = match held.state.text {
                0..=CLEARTYPE => Shading::ClearType,
                GRAYSCALE => Shading::Gray,
                _ => return Err(unmeasured()),
            };
            // 描画の設定を持つ描画先の、グラデーションの字の画素は測っていない。
            if run.params != 0 {
                return Err(unmeasured());
            }
            let ramp = gradient_ink(ctx.dll(), run.brush, &canvas).map_err(|case| unsupported(API, case))?.ok_or(unmeasured())?;
            let stamps = gradient(&set, run, &canvas, (&ramp, shading))?;
            return stamped(ctx, run, stamps);
        };
        if held.state.text == ALIASED && run.params == 0 {
            let rects = hard(&set, run)?;
            return filled(ctx, run, if bold { emboldened(rects) } else { rects });
        }
        let [red, green, blue, alpha] = solid.color;
        let smoothing = match held.state.text {
            0..=CLEARTYPE => Smoothing::ClearType(strength),
            // 灰色の滑らかさの描画の設定の値は測っていない。
            GRAYSCALE if run.params == 0 => Smoothing::Gray([red, green, blue]),
            _ => return Err(unmeasured()),
        };
        let opacity = Opacity { alpha, brush: solid.look.opacity }.both();
        let weights = match smoothing {
            Smoothing::ClearType(_) => Weights::of([red, green, blue], opacity, tuning),
            Smoothing::Gray(color) => Weights::gray(color, opacity),
        };
        let letters = outlined(&set, run, &canvas, (&weights, order, smoothing))?;
        if letters.is_empty() {
            return Ok(Reply::Return(0));
        }
        return paint(ctx, API, run.target, |_, _| Ok(Some(Draw::Letters(letters))));
    }
    let mut rects = dots(&set, run)?;
    if bold {
        rects = emboldened(rects);
    }
    let Some(_) = solid else {
        // 埋め込みのビットマップの点は、濃さ 255 の字の画素と同じ色になる (塗りの歩きとは丸めが違う)。
        let ramp = gradient_ink(ctx.dll(), run.brush, &canvas).map_err(|case| unsupported(API, case))?.ok_or(unmeasured())?;
        let mut stamps = Stamps::default();
        for [left, top, right, bottom] in rects {
            for y in top..bottom {
                for x in left..right {
                    stamp(&mut stamps, canvas.area, (&ramp, Shading::ClearType), ([i64::from(x), i64::from(y)], [255; 3]));
                }
            }
        }
        return stamped(ctx, run, stamps);
    };
    filled(ctx, run, rects)
}

/// 字の画素 `stamps` を一度に重ねる命令にする。
///
/// # 契約
/// - 拒む: [`paint`] の拒むもの
/// - 後: 命令が溜めた命令の終わりにある。画素が無ければ変わらない @test(sake::guests d2dgradtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, Stamps) -> Result<Reply, End>)]
fn stamped(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, stamps: Stamps) -> Result<Reply, End> {
    if stamps.is_empty() {
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, run.target, |_, _| Ok(Some(Draw::Stamps(stamps))))
}

/// 画素 `at` の濃さ `levels` の字の画素を、グラデーションの色で `stamps` に足す。
///
/// # 契約
/// - 後: 画素が範囲 `area` の中なら足す @test(sake::guests d2dgradtext::the_default_host_matches_windows)
pub(super) fn stamp(stamps: &mut Stamps, area: Area, (ramp, shading): (&Ramp, Shading), (at, levels): ([i64; 2], [u8; 3])) {
    let [x, y] = at;
    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else { return };
    let [blue, green, red, alpha] = ramp.unrounded(Point { x, y });
    let found = shading.stamp(levels, [red, green, blue, alpha]);
    stamps.add(area, at.into(), found);
}

/// 点の長方形 `rects` (画素) の全てを、ブラシの色で一度に塗る命令にする。
///
/// # 契約
/// - 拒む: [`paint`] の拒むもの
/// - 後: 命令が溜めた命令の終わりにある。長方形が無ければ変わらない @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, Vec<[i32; 4]>) -> Result<Reply, End>)]
fn filled(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, rects: Vec<[i32; 4]>) -> Result<Reply, End> {
    if rects.is_empty() {
        return Ok(Reply::Return(0));
    }
    let edges: Vec<[Real; 4]> = rects.into_iter().map(|rect| rect.map(Real::from_int)).collect();
    paint(ctx, API, run.target, |dll, canvas| {
        let canvas = Canvas { smooth: false, ..canvas };
        let placed = canvas.stamped(&edges).map_err(D2d1Case::from);
        placed.and_then(|placed| inked(dll, run.brush, (&canvas, placed))).map_err(|case| unsupported(API, case))
    })
}
