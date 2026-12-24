//! GDI+ の道のグラデーションの筆 (GpPathGradient) の 37 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない
//! (guest/gdippgrad.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix, GpPath};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::brush::blend::{Blend, Blended, Pairs, give_blend, replace_blend, reshape_blend, tell_count};
use crate::win::gdiplus::brush::kind::{Kind, change_kind, held_kind, tell_kind};
use crate::win::gdiplus::brush::turning::{Turning, give_turn, multiply_turn, set_turn, straighten_brush, turn_brush};
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::{self, Point, whole};
use crate::win::gdiplus::path::Path;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

use self::rules::CLAMP;
pub(in crate::win) use self::rules::PathGradient;

/// 道のグラデーションの筆の関数。
pub static APIS: [Api; 37] = [
    api!(Gdiplus, "GdipCreatePathGradient", typed gdip_create_path_gradient),
    api!(Gdiplus, "GdipCreatePathGradientFromPath", typed gdip_create_path_gradient_from_path),
    api!(Gdiplus, "GdipCreatePathGradientI", typed gdip_create_path_gradient_i),
    api!(Gdiplus, "GdipGetPathGradientBlend", typed gdip_get_path_gradient_blend),
    api!(Gdiplus, "GdipGetPathGradientBlendCount", typed gdip_get_path_gradient_blend_count),
    api!(Gdiplus, "GdipGetPathGradientCenterColor", typed gdip_get_path_gradient_center_color),
    api!(Gdiplus, "GdipGetPathGradientCenterPoint", typed gdip_get_path_gradient_center_point),
    api!(Gdiplus, "GdipGetPathGradientCenterPointI", typed gdip_get_path_gradient_center_point_i),
    api!(Gdiplus, "GdipGetPathGradientFocusScales", typed gdip_get_path_gradient_focus_scales),
    api!(Gdiplus, "GdipGetPathGradientGammaCorrection", typed gdip_get_path_gradient_gamma_correct_ion),
    api!(Gdiplus, "GdipGetPathGradientPath", typed gdip_get_path_gradient_path),
    api!(Gdiplus, "GdipGetPathGradientPointCount", typed gdip_get_path_gradient_point_count),
    api!(Gdiplus, "GdipGetPathGradientPresetBlend", typed gdip_get_path_gradient_preset_blend),
    api!(Gdiplus, "GdipGetPathGradientPresetBlendCount", typed gdip_get_path_gradient_preset_blend_count),
    api!(Gdiplus, "GdipGetPathGradientRect", typed gdip_get_path_gradient_rect),
    api!(Gdiplus, "GdipGetPathGradientRectI", typed gdip_get_path_gradient_rect_i),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorCount", typed gdip_get_path_gradient_surround_color_count),
    api!(Gdiplus, "GdipGetPathGradientSurroundColorsWithCount", typed gdip_get_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipGetPathGradientTransform", typed gdip_get_path_gradient_transform),
    api!(Gdiplus, "GdipGetPathGradientWrapMode", typed gdip_get_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipMultiplyPathGradientTransform", typed gdip_multiply_path_gradient_transform),
    api!(Gdiplus, "GdipResetPathGradientTransform", typed gdip_reset_path_gradient_transform),
    api!(Gdiplus, "GdipRotatePathGradientTransform", typed gdip_rotate_path_gradient_transform),
    api!(Gdiplus, "GdipScalePathGradientTransform", typed gdip_scale_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientBlend", typed gdip_set_path_gradient_blend),
    api!(Gdiplus, "GdipSetPathGradientCenterColor", typed gdip_set_path_gradient_center_color),
    api!(Gdiplus, "GdipSetPathGradientCenterPoint", typed gdip_set_path_gradient_center_point),
    api!(Gdiplus, "GdipSetPathGradientCenterPointI", typed gdip_set_path_gradient_center_point_i),
    api!(Gdiplus, "GdipSetPathGradientFocusScales", typed gdip_set_path_gradient_focus_scales),
    api!(Gdiplus, "GdipSetPathGradientGammaCorrection", typed gdip_set_path_gradient_gamma_correct_ion),
    api!(Gdiplus, "GdipSetPathGradientLinearBlend", typed gdip_set_path_gradient_linear_blend),
    api!(Gdiplus, "GdipSetPathGradientPresetBlend", typed gdip_set_path_gradient_preset_blend),
    api!(Gdiplus, "GdipSetPathGradientSigmaBlend", typed gdip_set_path_gradient_sigma_blend),
    api!(Gdiplus, "GdipSetPathGradientSurroundColorsWithCount", typed gdip_set_path_gradient_surround_colors_with_count),
    api!(Gdiplus, "GdipSetPathGradientTransform", typed gdip_set_path_gradient_transform),
    api!(Gdiplus, "GdipSetPathGradientWrapMode", typed gdip_set_path_gradient_wrap_mode),
    api!(Gdiplus, "GdipTranslatePathGradientTransform", typed gdip_translate_path_gradient_transform),
];

/// 点の並びから作った筆の、中心の色 (不透明な黒)。
const BLACK: u32 = 0xff00_0000;
/// 道から作った筆の、中心の色 (不透明な白)。
const WHITE: u32 = 0xffff_ffff;

impl Turning for PathGradient {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Blended for PathGradient {
    fn blend(&self) -> &Blend {
        &self.blend
    }

    fn set_blend(&mut self, blend: Blend) {
        self.blend = blend.through_mirror();
    }
}

/// 道のグラデーション `gradient` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: `gradient` が `None` なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
fn give_gradient(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, gradient: Option<PathGradient>, out: Va) -> Result<Reply, End> {
    match gradient {
        Some(gradient) => objects::give_object(ctx, api, Brush::PathGradient(gradient), out),
        None => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `count` 個の点 `points` の囲む筆を作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`objects::read_points`] と [`give_gradient`] の拒むもの
/// - 後: [`PathGradient::around`] の拒む点か塗り方なら NULL を書いて OutOfMemory、他は中心が不透明な黒の筆のポインタを書いて Ok。点を読めなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize), u32, Va, fn(u32) -> Real) -> Result<Reply, End>)]
fn give_around(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, points: (Va, usize), wrap: u32, out: Va, real: fn(u32) -> Real) -> Result<Reply, End> {
    let points = match objects::read_points(ctx, api, points, real)? {
        Ok(points) => points,
        Err(reply) => return Ok(reply),
    };
    give_gradient(ctx, api, PathGradient::around(&points, (BLACK, wrap)), out)
}

/// 筆の点の数を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの、他の種類の筆なら `AnotherBrush`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は点の数を書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va)) -> Result<Reply, End>)]
fn tell_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, api, brush, out, |brush: &Brush| match PathGradient::part(brush) {
        Some(part) => u32::try_from(part.surround.len()).map_err(|_| unsupported(api, GdiplusCase::ManyPoints)),
        None => Err(unsupported(api, GdiplusCase::AnotherBrush)),
    })
}

/// 中心の点を `point` に替える。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か点が NULL なら InvalidParameter、他は中心だけを替えて Ok。点を読めなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(u32) -> Real) -> Result<Reply, End>)]
fn move_center(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, point): (u32, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if brush == 0 || point.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match ctx.read_or_raise::<[u32; 2]>(point)? {
        Ok(words) => change_kind(ctx, api, brush, |part: &mut PathGradient| {
            let [x, y] = words.map(real);
            part.center = Point { x, y };
            Ok(())
        }),
        Err(reply) => Ok(reply),
    }
}

/// `GdipCreatePathGradient(点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_around`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、点が NULL か数が負なら NULL を書いて OutOfMemory、他は [`give_around`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
fn gdip_create_path_gradient(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradient";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) if points.get() != 0 => give_around(ctx, API, (points, count), wrap.0, out, Real::from_bits),
        Ok(_) | Err(_) => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePathGradientFromPath(道, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`give_gradient`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、道が NULL なら NULL を書いて OutOfMemory、他は、道の全ての点 (曲線の制御点も) を囲む点とし、中心の色が白で塗り方が 4 (WrapModeClamp) の筆の、[`give_gradient`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, Va)) -> Result<Reply, End>)]
fn gdip_create_path_gradient_from_path(ctx: &mut Ctx<'_, '_, Gdiplus>, (path, out): (GpPath, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradientFromPath";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    match objects::held_object::<Path>(ctx, API, path.0)? {
        Ok(path) => give_gradient(ctx, API, PathGradient::around(&path.points(), (WHITE, CLAMP)), out),
        Err(_) => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// `GdipCreatePathGradientI(整数の点の並び, 数, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_around`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、点か出力先が NULL なら InvalidParameter、数が負なら OutOfMemory で、出力先に触れない。他は [`give_around`] の答えで、整数は最も近い REAL に直す @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End>)]
fn gdip_create_path_gradient_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (points, count, wrap, out): (Va, DataLength, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreatePathGradientI";
    if let Some(status) = objects::refused_pointers(ctx, &[out, points]) {
        return Ok(status.reply());
    }
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) => give_around(ctx, API, (points, count), wrap.0, out, whole),
        Err(_) => Ok(Status::OutOfMemory.reply()),
    }
}

/// `GdipGetPathGradientBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_factors`] を書く @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<PathGradient>(ctx, "GdipGetPathGradientBlend", out, Pairs::of_factors)
}

/// `GdipGetPathGradientBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、係数の並びの数。色の並びを持つ筆ではその数 @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<PathGradient>(ctx, "GdipGetPathGradientBlendCount", (brush.0, out), Blend::count)
}

/// `GdipGetPathGradientCenterColor(筆, ARGB の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の色 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_center_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterColor", brush.0, out, |part: &PathGradient| [part.color])
}

/// `GdipGetPathGradientCenterPoint(筆, 点の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の点 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_center_point(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterPoint", brush.0, out, |part: &PathGradient| [part.center.x.bits(), part.center.y.bits()])
}

/// `GdipGetPathGradientCenterPointI(筆, 整数の点の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の点に 0.5 を足して負の無限大の方向へ丸めた整数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_center_point_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterPointI", brush.0, out, |part: &PathGradient| [part.center.x.to_int(), part.center.y.to_int()])
}

/// `GdipGetPathGradientFocusScales(筆, 横の倍率の出力先, 縦の倍率の出力先)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は渡された倍率のまま書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_focus_scales(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, across, down): (GpBrush, Va, Va)) -> Result<Reply, End> {
    if across.get() == 0 || down.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<PathGradient>(ctx, "GdipGetPathGradientFocusScales", brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        memory.write_u32(across, part.focus[0].bits())?;
        memory.write_u32(down, part.focus[1].bits())
    })?;
    Ok(ctx.or_raise(written).err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetPathGradientGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、渡された BOOL のまま @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_gamma_correct_ion(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientGammaCorrection", brush.0, out, |part: &PathGradient| [part.gamma])
}

/// `GdipGetPathGradientPath(筆, 道)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起きていなくても、引数が NULL でも、どこにも触れずに NotImplemented (Windows の答え) @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpPath)) -> Result<Reply, End>)]
const fn gdip_get_path_gradient_path(_ctx: &mut Ctx<'_, '_, Gdiplus>, (_, _): (GpBrush, GpPath)) -> Result<Reply, End> {
    Ok(Status::NotImplemented.reply())
}

/// `GdipGetPathGradientPointCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_points`] の拒むもの
/// - 後: [`tell_points`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_point_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_points(ctx, "GdipGetPathGradientPointCount", (brush.0, out))
}

/// `GdipGetPathGradientPresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: 筆も色の出力先も NULL でなく、数が負なら OutOfMemory、他は [`give_blend`] の答えで、[`Pairs::of_last_colors`] を書く @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if brush.0 != 0 && colors.get() != 0 && count.0.cast_signed() < 0 {
        return Ok(Status::OutOfMemory.reply());
    }
    give_blend::<PathGradient>(ctx, "GdipGetPathGradientPresetBlend", (brush, colors, places, count), Pairs::of_last_colors)
}

/// `GdipGetPathGradientPresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、色の並びの数。持たなければ 0 @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_preset_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<PathGradient>(ctx, "GdipGetPathGradientPresetBlendCount", (brush.0, out), |blend| blend.colors().map_or(0, <[_]>::len))
}

/// `GdipGetPathGradientRect(筆, 長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、点を囲む長方形 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientRect", brush.0, out, |part: &PathGradient| part.rect.map(Real::bits))
}

/// `GdipGetPathGradientRectI(筆, 整数の長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、点を囲む長方形の値に 0.5 を足して負の無限大の方向へ丸めた整数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientRectI", brush.0, out, |part: &PathGradient| part.rect.map(Real::to_int))
}

/// `GdipGetPathGradientSurroundColorCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_points`] の拒むもの
/// - 後: [`tell_points`] の答え。囲む色をいくつ渡しても点の数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_surround_color_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_points(ctx, "GdipGetPathGradientSurroundColorCount", (brush.0, out))
}

/// `GdipGetPathGradientSurroundColorsWithCount(筆, ARGB の並びの出力先, 数の入出力)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か色の出力先が NULL なら InvalidParameter、数が点の数より少なければ InvalidParameter でどこにも触れない。他は点ごとの色を書き、数を [`PathGradient::told_colors`] に替えて Ok。読み書きできなければ (数が NULL でも) access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_surround_colors_with_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Reply, End> {
    if colors.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<PathGradient>(ctx, "GdipGetPathGradientSurroundColorsWithCount", brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let room = match ctx.read_or_raise::<u32>(count)? {
        Ok(room) => room.cast_signed(),
        Err(reply) => return Ok(reply),
    };
    if !usize::try_from(room).is_ok_and(|room| room >= part.surround.len()) {
        return Ok(Status::InvalidParameter.reply());
    }
    let told = part.told_colors();
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = colors;
        for color in &part.surround {
            memory.write_u32(at, *color)?;
            at = at.wrapping_add(4);
        }
        memory.write_u32(count, told)
    })?;
    Ok(ctx.or_raise(written).err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`give_turn`] の拒むもの
/// - 後: [`give_turn`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    give_turn::<PathGradient>(ctx, "GdipGetPathGradientTransform", handles)
}

/// `GdipGetPathGradientWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、塗り方の番号 @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_get_path_gradient_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientWrapMode", brush.0, out, |part: &PathGradient| [part.wrap])
}

/// `GdipMultiplyPathGradientTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`multiply_turn`] の拒むもの
/// - 後: [`multiply_turn`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
fn gdip_multiply_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    multiply_turn::<PathGradient>(ctx, "GdipMultiplyPathGradientTransform", args)
}

/// `GdipResetPathGradientTransform(筆)`。
///
/// # 契約
/// - 拒む: [`straighten_brush`] の拒むもの
/// - 後: [`straighten_brush`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
fn gdip_reset_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    straighten_brush::<PathGradient>(ctx, "GdipResetPathGradientTransform", brush.0)
}

/// `GdipRotatePathGradientTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、回転を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, EnumNumber)) -> Result<Reply, End>)]
fn gdip_rotate_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipRotatePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipScalePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、倍率を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn gdip_scale_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipScalePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipSetPathGradientBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: 位置が NULL なら InvalidParameter、他は [`replace_blend`] の答えで、混ぜ方を [`Blend::of_factor_words`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    replace_blend::<PathGradient, _>(ctx, "GdipSetPathGradientBlend", (brush, values, places, count), Blend::of_factor_words)
}

/// `GdipSetPathGradientCenterColor(筆, ARGB)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、中心の色を替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_center_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, color): (GpBrush, Color)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientCenterColor", brush.0, |part: &mut PathGradient| {
        part.color = color.0;
        Ok(())
    })
}

/// `GdipSetPathGradientCenterPoint(筆, 点)`。
///
/// # 契約
/// - 拒む: [`move_center`] の拒むもの
/// - 後: [`move_center`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_center_point(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, point): (GpBrush, Va)) -> Result<Reply, End> {
    move_center(ctx, "GdipSetPathGradientCenterPoint", (brush.0, point), Real::from_bits)
}

/// `GdipSetPathGradientCenterPointI(筆, 整数の点)`。
///
/// # 契約
/// - 拒む: [`move_center`] の拒むもの
/// - 後: [`move_center`] の答えで、整数は最も近い REAL に直す @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_center_point_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, point): (GpBrush, Va)) -> Result<Reply, End> {
    move_center(ctx, "GdipSetPathGradientCenterPointI", (brush.0, point), whole)
}

/// `GdipSetPathGradientFocusScales(筆, 横の倍率, 縦の倍率)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、倍率を確かめずに替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_focus_scales(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, across, down): (GpBrush, Real, Real)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientFocusScales", brush.0, |part: &mut PathGradient| {
        part.focus = [across, down];
        Ok(())
    })
}

/// `GdipSetPathGradientGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、ガンマの直しを替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Bool32)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_gamma_correct_ion(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, gamma): (GpBrush, Bool32)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientGammaCorrection", brush.0, |part: &mut PathGradient| {
        part.gamma = gamma.0;
        Ok(())
    })
}

/// `GdipSetPathGradientLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::triangle`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_linear_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<PathGradient>(ctx, "GdipSetPathGradientLinearBlend", brush.0, Blend::triangle(focus, scale))
}

/// `GdipSetPathGradientPresetBlend(筆, 色, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: [`replace_blend`] の答えで、混ぜ方を [`Blend::of_colors`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    replace_blend::<PathGradient, _>(ctx, "GdipSetPathGradientPresetBlend", args, Blend::of_colors)
}

/// `GdipSetPathGradientSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::sigma`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_sigma_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<PathGradient>(ctx, "GdipSetPathGradientSigmaBlend", brush.0, Blend::sigma(focus, scale))
}

/// `GdipSetPathGradientSurroundColorsWithCount(筆, ARGB の並び, 数)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 起きていなければ GdiplusNotInitialized、筆か色が NULL か、数が 0 以下か点の数より多ければ InvalidParameter で何も変えない。他は点ごとの色を替えて Ok。足りない点は渡された終わりの色になる。読めなければ (数が NULL でも) access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_surround_colors_with_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetPathGradientSurroundColorsWithCount";
    if let Some(status) = objects::refused_output(ctx, colors) {
        return Ok(status.reply());
    }
    let points = match held_kind::<PathGradient>(ctx, API, brush.0)? {
        Ok(part) => part.surround.len(),
        Err(status) => return Ok(status.reply()),
    };
    let given = match ctx.read_or_raise::<u32>(count)? {
        Ok(given) => given.cast_signed(),
        Err(reply) => return Ok(reply),
    };
    let given = match usize::try_from(given) {
        Ok(given) if given > 0 && given <= points => given,
        Ok(_) | Err(_) => return Ok(Status::InvalidParameter.reply()),
    };
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut held = Vec::new();
        let mut at = colors;
        for _ in 0..given {
            held.push(memory.read_u32(at)?);
            at = at.wrapping_add(4);
        }
        Ok(held)
    })?;
    match ctx.or_raise(read) {
        Ok(held) => change_kind(ctx, API, brush.0, |part: &mut PathGradient| {
            part.surround_with(&held);
            Ok(())
        }),
        Err(reply) => Ok(reply),
    }
}

/// `GdipSetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: [`set_turn`] の答えで、筆の行列を渡された行列に替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    set_turn::<PathGradient, _>(ctx, "GdipSetPathGradientTransform", handles, |_, by| *by)
}

/// `GdipSetPathGradientWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、塗り方を [`PathGradient::rewrap`] で替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, EnumNumber)) -> Result<Reply, End>)]
fn gdip_set_path_gradient_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientWrapMode", brush.0, |part: &mut PathGradient| {
        part.rewrap(wrap.0);
        Ok(())
    })
}

/// `GdipTranslatePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、移動を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn gdip_translate_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipTranslatePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.translated(x, y, order))
}
