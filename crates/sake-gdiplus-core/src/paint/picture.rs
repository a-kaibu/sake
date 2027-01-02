//! `GdipDrawImage` の仲間が共に使う描き方。呼び出しは [`calls`]。
//!
//! 絵の画素を、塗りと同じ描き込み (合成の仕方・切り抜き・描く先の色の並び) で置く。指定する位置と大きさが整数の、拡大縮小なしと、最近傍と双線形の拡大縮小を、
//! 移動と拡大の変換の下でも扱い、回転や傾きや反転の下では元の範囲を色を変えずに置く (guest/gdipdi.golden・gdipdk.golden・gdipdl.golden・gdiprr.golden・gdipia.golden・gdipxf.golden・gdiprt.golden)。

use sake_winapi::step::Halt;
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_gdiplus_rules::paint::fraction::Aim;
use sake_gdiplus_rules::paint::area::{ROUGH, reach};
use sake_gdiplus_rules::paint::stretch::Kernel;
use sake_gdiplus_rules::paint::sample::{Boxed, Span, Taken, covered, whole_rect};
use sake_gdiplus_rules::paint::turned::{Setting, Tilted};
use sake_geom::{Point, Size};
use sake_vector::real::Real;
use sake_gdiplus_rules::paint::slant::Slant;
use sake_gdiplus_rules::matrix::Order;

pub mod calls;
mod natural;
mod placed;
mod refused;
mod smooth;
pub mod thumbnail;

pub(super) use placed::Placed;

use placed::{Laying, Sampling};
use natural::Natural;
use refused::{Drawn, refused};
use smooth::{Frame, onto_pixels, smooth};

use sake_gdiplus_rules::attributes::Adjust;
use crate::cases::GdiplusCase;
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::area::Reach;
use sake_gdiplus_rules::pixel::plane::Plane;
use crate::paint::ink::Ink;
use crate::image::calls::{keyed, resolution_of};
use crate::paint::canvas::Canvas;
use crate::paint::{Drawn as Painted, State, canvas_of, cover_ink};
use sake_gdiplus_rules::status::Status;

/// 最近傍の補間 (`InterpolationModeNearestNeighbor`)。
const NEAREST: u32 = 5;

/// 双線形の補間 (`InterpolationModeBilinear`。既定と low quality もこの番号になる)。
const BILINEAR: u32 = 3;

/// 双三次の補間 (`InterpolationModeBicubic`)。
const BICUBIC: u32 = 4;
const HQ_BILINEAR: u32 = 6;
const HQ_BICUBIC: u32 = 7;

/// 絵を置く位置と大きさと、元の範囲。大きさが無ければ絵の大きさ、元の範囲が無ければ絵の全体。
#[derive(Clone, Copy, Debug)]
struct Place {
    /// 描く先の始まり。
    at: (Real, Real),
    /// 描く大きさ。
    size: Option<(Real, Real)>,
    /// 元の範囲 (x, y, 幅, 高さ)。
    part: Option<[Real; 4]>,
    /// 元の画素の色の変え方。
    adjust: Option<Adjust>,
    /// 長方形でない描く先の、左上と右上と左下。指定すると `at` と `size` は使わない。
    slant: Option<Slant>,
    /// 元の範囲を長さの単位で指定したか。
    lengths: bool,
}

/// 確かめて型にした、描く絵と置く先。
struct Checked {
    canvas: Canvas,
    plane: Plane,
    colors: Vec<u32>,
    target: Aim,
    /// 元の範囲。
    taken: Boxed,
    /// 置く先の変換。
    placing: Matrix,
    /// 大きさを省いた、画面と違う解像度の絵なら、置く位置と描く大きさ。
    natural: Option<[(Real, Real); 2]>,
}

/// 描く先 `graphics` に絵 `image` を置く。
///
/// # 契約
/// - 拒む: 整数でないか負の大きさや、整数でない位置と元の範囲や、大きさの無い元の範囲なら `ImageShape`、大きさの無い指定で、描く先の絵の解像度が画面と違うか、絵の解像度が測っていない書き方か、解像度が画面と違うかファイルの絵を変換して描くか、解像度の違う絵に元の範囲か色の変え方があれば `ImageDpi`、描く先が [`canvas_of`] の拒む DC かウィンドウなら `PaintedDevice`、
///   光の強さで混ぜるなら `DrawnGamma`、長さの単位で画素が 1 でなければ `TransformedDrawing`、双三次や高品質の拡大縮小なら `ImageSampling`、
///   灰色など描けない色の絵か、色の変え方を指定した番号・555・48・64 ビットの絵か、描く先と同じ絵なら `ImageSource`
/// - 後: 描く先か絵が NULL なら InvalidParameter、絵を貸し出していれば ObjectBusy。大きさが 0 なら何も描かず Ok @test(sake::guests gdipdi::the_default_host_matches_windows)
fn draw(state: &mut State<'_>, (graphics, image): (u32, u32), place: Place) -> Result<Painted, Halt> {
    let held = match crate::objects::held(state.image.graphics, graphics)? {
        Ok(held) => held.clone(),
        Err(status) => return Ok(Painted::Done(status)),
    };
    draw_on(state, &held, image, place)
}

/// 描く先の中身 `held` に絵 `image` を置く。
fn draw_on(state: &mut State<'_>, held: &Graphics, image: u32, place: Place) -> Result<Painted, Halt> {
    let checked = match check(state, held, image, place)? {
        Ok(checked) => checked,
        Err(status) => return Ok(Painted::Done(status)),
    };
    match lay(checked, (held.interpolation, held.shifted()), place.adjust)? {
        Ok((canvas, ink, area)) => cover_ink(state, &canvas, &ink, area),
        Err(status) => Ok(Painted::Done(status)),
    }
}

/// 絵と置き方を確かめる。描かずに返すなら、その Status。
fn check(state: &State<'_>, held: &Graphics, image: u32, Place { at: (x, y), size, part, adjust, slant, lengths }: Place) -> Result<Result<Checked, Status>, Halt> {
    let resolution = match resolution_of(state.image.images, state.image.sheets, image)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let (plane, busy, loaded, colors) = match keyed(state.image.images, state.image.sheets, image)? {
        Ok((_, sheet)) => (sheet.plane, sheet.loan.map(|_| sheet.busy), sheet.source.is_some(), if sheet.plane.format.indexed() { sheet.palette.colors.clone() } else { Vec::new() }),
        Err(status) => return Ok(Err(status)),
    };
    // 長さの単位の画素の数は絵の解像度で変わる。
    if lengths && !resolution.is_screen() {
        return Err(Halt::Refused(GdiplusCase::ImageUnit.into()));
    }
    // 画素の中心をずらす描き方は、世界の変換も反転も色の変え方も元の範囲の指定も無い、最近傍と双線形の絵を測った。
    if held.shifted() && (part.is_some() || adjust.is_some() || slant.is_some() || !held.placing().is_identity() || !resolution.is_screen() || !matches!(held.interpolation, NEAREST | BILINEAR)) {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    // 元の範囲の幅や高さが負なら、その向きに裏返して描く。
    let taken = match part {
        Some(part) => {
            let Some([x, y, width @ (..=-1 | 1..), height @ (..=-1 | 1..)]) = whole_rect(part) else { return Err(Halt::Refused(GdiplusCase::ImageShape.into())) };
            Boxed { x, y, width, height }
        }
        None => Boxed { x: 0, y: 0, width: plane.width.cast_signed(), height: plane.height.cast_signed() },
    };
    // 大きさを省いた、画面と違う解像度の絵は、元を装置へ写す行列から画素の位置を求める。
    let natural = size.is_none() && slant.is_none() && !resolution.is_screen();
    if natural && part.is_some() {
        return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
    }
    // 平行四辺形の描く先は、元の範囲をそのままの大きさで置いて、平行四辺形へ写す変換を世界の変換の前に掛ける。
    let (x, y, width, height, placing) = if let Some(slant) = slant {
        let [wide, tall] = [taken.width, taken.height].map(Real::from_int);
        (Real::ZERO, Real::ZERO, wide, tall, slant.onto([wide, tall]).multiplied(&held.placing(), Order::Append))
    } else {
        let (width, height) = match size {
            Some(size) => size,
            // 大きさを省くと解像度で大きさが決まる。読み込んだ絵と画面と違う解像度の絵は、恒等の変換で描く形だけを測った。
            None => match resolution.drawn_size(Size { width: plane.width, height: plane.height }) {
                Some([width, height]) if (!loaded && resolution.is_screen()) || held.placing().is_identity() => (width, height),
                _ => return Err(Halt::Refused(GdiplusCase::ImageDpi.into())),
            },
        };
        (x, y, width, height, held.placing())
    };
    let real = [x, y, width, height];
    let Some(target) = Aim::of(real) else { return Err(Halt::Refused(GdiplusCase::ImageShape.into())) };
    if target.boxed().is_some_and(|boxed| boxed.width == 0 || boxed.height == 0) {
        return Ok(Err(Status::Ok));
    }
    if let Some(busy) = busy { return Ok(Err(busy)); }
    if held.target == Target::Image(image) {
        return Err(Halt::Refused(GdiplusCase::ImageSource.into()));
    }
    if size.is_none() {
        // 描く先の絵の解像度でも大きさが変わる。
        if let Target::Image(onto) = held.target {
            match resolution_of(state.image.images, state.image.sheets, onto)? {
                Ok(resolution) if !resolution.is_screen() => return Err(Halt::Refused(GdiplusCase::ImageDpi.into())),
                Ok(_) => {}
                Err(status) => return Ok(Err(status)),
            }
        }
    }
    let canvas = match canvas_of(state, held)? {
        Ok(canvas) => canvas,
        Err(status) => return Ok(Err(status)),
    };
    if matches!(held.quality, 2 | 3) {
        return Err(Halt::Refused(GdiplusCase::DrawnGamma.into()));
    }
    if !held.page.dots().equals(Real::ONE) {
        return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into()));
    }
    let natural = natural.then_some([(x, y), (width, height)]);
    Ok(Ok(Checked { canvas, plane, colors, target, taken, placing, natural }))
}

/// 画素の置き方と届く範囲を決める。描くものが無ければ Ok の Status。
fn lay(Checked { canvas, plane, colors, target, taken, placing, natural }: Checked, (interpolation, shifted): (u32, bool), adjust: Option<Adjust>) -> Result<Result<(Canvas, Ink, Reach), Status>, Halt> {
    let (origin, extent) = ([taken.x, taken.y], [taken.width.unsigned_abs(), taken.height.unsigned_abs()]);
    let backward = taken.width < 0 || taken.height < 0;
    if let Some([at, drawn]) = natural {
        if adjust.is_some() {
            return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
        }
        let source = Size { width: plane.width, height: plane.height };
        let (mapped, sampling, Boxed { x, y, width, height }) = Natural { at, drawn, source, interpolation: interpolation }.lay().map_err(|case| Halt::Refused(case.into()))?;
        let area = reach([x, y, width, height].map(Real::from_int), ROUGH, canvas.size);
        let ink = Ink::Image(Placed { plane, colors, laying: Laying::Resampled(mapped), sampling, adjust: None });
        return Ok(Ok((canvas, ink, area)));
    }
    let straight = target.straight(&placing).filter(|_| !backward);
    let spans = match straight {
        Some([along, upright]) => {
            let span = if shifted { Span::centred } else { Span::new };
            let across = span(along, Taken { origin: origin[0], length: extent[0] });
            let down = span(upright, Taken { origin: origin[1], length: extent[1] });
            let (Some(across), Some(down)) = (across, down) else { return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())) };
            Some((across, down))
        }
        // 回転や傾きや反転は、描く画素ごとに元の画素を引く (guest/gdiprt.golden)。
        None => None,
    };
    if shifted && spans.is_none() {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    // 双三次と高品質の補間は、変換後の位置と大きさが整数で、色の行列とキーの無い形を測った。
    let device = straight.and_then(onto_pixels);
    let whole = !backward && origin == [0, 0] && extent == [plane.width, plane.height];
    // 変換があるときは、絵の全体を指定なしで描く形だけを測った。
    let plain = device.is_some() && (placing.is_identity() || whole && adjust.is_none()) && adjust.is_none_or(|adjust| adjust.only_wraps());
    let wrap = adjust.and_then(|adjust| adjust.wrap());
    // 同じ大きさで整数の位置なら、どの指定でも画素をそのまま写す。
    let sampling = match interpolation {
        _ if spans.is_some_and(|(across, down)| across.copies() && down.copies()) => Sampling::Nearest,
        NEAREST => Sampling::Nearest,
        BILINEAR => Sampling::Bilinear,
        BICUBIC if plain || adjust.is_none() => Sampling::Cubic,
        // 高品質の補間の Clamp は、外の色の混ぜ方が分かっていない。
        HQ_BILINEAR if plain && wrap.and_then(Wrap::outside).is_none() => Sampling::Stretched(Kernel::Tent),
        HQ_BICUBIC if plain && wrap.and_then(Wrap::outside).is_none() => Sampling::Stretched(Kernel::Cubic),
        _ => return Err(Halt::Refused(GdiplusCase::ImageSampling.into())),
    };
    let (picture, origin) = (Size { width: plane.width, height: plane.height }, Point { x: origin[0], y: origin[1] });
    let smoothing = matches!(sampling, Sampling::Cubic | Sampling::Stretched(_));
    let smoothed = device.filter(|_| smoothing && (sampling != Sampling::Cubic || plain)).and_then(|dest| Some((dest, smooth(sampling, Frame { dest, picture, origin, extent: Size { width: extent[0], height: extent[1] }, wrap })?)));
    // 世界の変換の下で整数の位置と大きさにならない双三次は、画素ごとに元の位置を引く (guest/gdiprtb.golden)。
    let pointwise = sampling == Sampling::Cubic && adjust.is_none() && !placing.is_identity() && device.is_none();
    let spans = spans.filter(|_| !pointwise);
    if let Some(case) = refused(Drawn { plane, extent: Size { width: extent[0], height: extent[1] }, adjust: adjust.as_ref(), sampling, spans, whole, fraction: straight.filter(|_| target.boxed().is_none()).map(|[across, upright]| [across.length, upright.length]) }) {
        return Err(Halt::Refused(case.into()));
    }
    let (laying, area) = if let Some((dest, laying)) = smoothed {
        (laying, reach([dest.x, dest.y, dest.width, dest.height].map(Real::from_int), ROUGH, canvas.size))
    } else if smoothing && spans.is_some() {
        return Err(Halt::Refused(GdiplusCase::ImageSampling.into()));
    } else if let Some((across, down)) = spans {
        let Some(Boxed { x: left, y: top, width: wide, height: tall }) = covered(across, down) else { return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())) };
        if wide <= 0 || tall <= 0 {
            return Ok(Err(Status::Ok));
        }
        (Laying::Straight { across, down }, reach([left, top, wide, tall].map(Real::from_int), ROUGH, canvas.size))
    } else {
        let source = Size { width: plane.width, height: plane.height };
        let Some(tilted) = target.boxed().and_then(|dest| Tilted::new(&placing, Setting { dest, source, taken })) else { return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())) };
        // 回転の下の一対一の双三次は測っていない。
        // 装置の軸に沿わない回転の双三次は、実機と一画素の一段の違いが残る行列の丸めがあるので引き受けない。
        if sampling == Sampling::Cubic && (!tilted.square() || tilted.one_to_one()) {
            return Err(Halt::Refused(GdiplusCase::ImageSampling.into()));
        }
        let area = tilted.reach(canvas.size);
        (Laying::Tilted { tilted: Box::new(tilted), width: canvas.size.width }, area)
    };
    let ink = Ink::Image(Placed { plane, colors, laying, sampling, adjust: adjust.map(Box::new) });
    Ok(Ok((canvas, ink, area)))
}
