//! GDI+ の線のグラデーションの筆 (GpLineGradient) の 29 個の関数。
//!
//! 計算は [`rules`] にある。Windows は筆の種類を確かめず、線のグラデーションでない筆を渡すと筆の外を読み書きして落ちるので、
//! [`GdiplusCase::AnotherBrush`] で止める。どの関数も最後のエラーを変えない (guest/gdipline.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::matrix::{Matrix, Order};
use crate::win::gdiplus::objects::{self, Point, whole};
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

use self::rules::Blend;
pub(in crate::win) use self::rules::Line;

/// 線のグラデーションの筆の関数。
pub static APIS: [Api; 29] = [
    api!(Gdiplus, "GdipCreateLineBrush", create_line_brush),
    api!(Gdiplus, "GdipCreateLineBrushFromRect", create_line_brush_from_rect),
    api!(Gdiplus, "GdipCreateLineBrushFromRectI", create_line_brush_from_rect_i),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngle", create_line_brush_from_rect_with_angle),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngleI", create_line_brush_from_rect_with_angle_i),
    api!(Gdiplus, "GdipCreateLineBrushI", create_line_brush_i),
    api!(Gdiplus, "GdipGetLineBlend", get_line_blend),
    api!(Gdiplus, "GdipGetLineBlendCount", get_line_blend_count),
    api!(Gdiplus, "GdipGetLineColors", get_line_colors),
    api!(Gdiplus, "GdipGetLineGammaCorrection", get_line_gamma_correction),
    api!(Gdiplus, "GdipGetLinePresetBlend", get_line_preset_blend),
    api!(Gdiplus, "GdipGetLinePresetBlendCount", get_line_preset_blend_count),
    api!(Gdiplus, "GdipGetLineRect", get_line_rect),
    api!(Gdiplus, "GdipGetLineRectI", get_line_rect_i),
    api!(Gdiplus, "GdipGetLineTransform", get_line_transform),
    api!(Gdiplus, "GdipGetLineWrapMode", get_line_wrap_mode),
    api!(Gdiplus, "GdipMultiplyLineTransform", multiply_line_transform),
    api!(Gdiplus, "GdipResetLineTransform", reset_line_transform),
    api!(Gdiplus, "GdipRotateLineTransform", rotate_line_transform),
    api!(Gdiplus, "GdipScaleLineTransform", scale_line_transform),
    api!(Gdiplus, "GdipSetLineBlend", set_line_blend),
    api!(Gdiplus, "GdipSetLineColors", set_line_colors),
    api!(Gdiplus, "GdipSetLineGammaCorrection", set_line_gamma_correction),
    api!(Gdiplus, "GdipSetLineLinearBlend", set_line_linear_blend),
    api!(Gdiplus, "GdipSetLinePresetBlend", set_line_preset_blend),
    api!(Gdiplus, "GdipSetLineSigmaBlend", set_line_sigma_blend),
    api!(Gdiplus, "GdipSetLineTransform", set_line_transform),
    api!(Gdiplus, "GdipSetLineWrapMode", set_line_wrap_mode),
    api!(Gdiplus, "GdipTranslateLineTransform", translate_line_transform),
];

/// 混ぜ方の並びの長さの上限 (256 MiB)。これより長い並びの写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_PAIRS: usize = 0x0200_0000;

/// ゲストの渡した並びの数 `count` (INT)。
///
/// # 契約
/// - 拒む: 0 以下なら `None`
/// - 後: 1 以上の数
#[flux_rs::spec(fn(i32) -> Option<usize{v: v > 0}>)]
fn some_pairs(count: i32) -> Option<usize> {
    match usize::try_from(count) {
        Ok(count) if count > 0 => Some(count),
        Ok(_) | Err(_) => None,
    }
}

impl Blend {
    /// 並びの数 (GdipGetLineBlendCount)。
    ///
    /// # 契約
    /// - 後: 一つの係数は 1、他は並びの長さ @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの渡した長さ
    #[flux_rs::spec(fn(&Self) -> usize)]
    const fn count(&self) -> usize {
        match self {
            Blend::One(_) => 1,
            Blend::Factors(pairs) => pairs.len(),
            Blend::Colors(pairs) => pairs.len(),
        }
    }

    /// 色の並び。
    ///
    /// # 契約
    /// - 拒む: 色の並びを持たなければ `None`
    /// - 後: 色と位置の並び
    ///
    /// 篩型で絞らない: 色はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self) -> Option<&[(u32, Real)]>)]
    fn colors(&self) -> Option<&[(u32, Real)]> {
        match self {
            Blend::Colors(pairs) => Some(pairs),
            Blend::One(_) | Blend::Factors(_) => None,
        }
    }
}

impl Line {
    /// 混ぜ方を `blend` に替える。
    ///
    /// # 契約
    /// - 拒む: `blend` が状態ならその状態
    /// - 後: 混ぜ方だけが替わる
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn reblend(&mut self, blend: Result<Blend, Status>) -> Result<(), Status> {
        self.blend = blend?;
        Ok(())
    }

    /// 行列を、順の番号 `order` で `change` した行列にする。
    ///
    /// # 契約
    /// - 拒む: 順が 0 でも 1 でもなければ InvalidParameter
    /// - 後: 行列だけが替わる @test(sake::guests gdipline::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn<F>(&mut Self, u32, F) -> Result<(), Status>)]
    fn turn<F: FnOnce(&Matrix, Order) -> Matrix>(&mut self, order: u32, change: F) -> Result<(), Status> {
        let Some(order) = Order::of(order) else { return Err(Status::InvalidParameter) };
        self.matrix = change(&self.matrix, order);
        Ok(())
    }

    /// 行列を、自分の行列と `by` の `product` にする。
    ///
    /// # 契約
    /// - 拒む: `by` に逆が無ければ InvalidParameter
    /// - 後: 行列だけが替わる。積に逆が無くてもよい @test(sake::guests gdipline::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn multiply<F: FnOnce(&Matrix, &Matrix) -> Matrix>(&mut self, by: &Matrix, product: F) -> Result<(), Status> {
        if by.inverted().is_none() {
            return Err(Status::InvalidParameter);
        }
        self.matrix = product(&self.matrix, by);
        Ok(())
    }
}

/// ポインタ `handle` の線のグラデーション。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、他の種類の筆なら `AnotherBrush`
/// - 後: NULL なら InvalidParameter、他はその筆の写し @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str, u32) -> Result<Result<Line, Status>, End>)]
fn held_line(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<Line, Status>, End> {
    match objects::held_object::<Brush>(ctx, api, handle)? {
        Ok(Brush::Line(line)) => Ok(Ok(line)),
        Ok(Brush::Solid { .. } | Brush::Hatch { .. }) => Err(unsupported(api, GdiplusCase::AnotherBrush)),
        Err(status) => Ok(Err(status)),
    }
}

/// ポインタ `handle` の線のグラデーションの混ぜ方についての数 `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの、他の種類の筆なら `AnotherBrush`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は数を書いて Ok。書けなければ access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(&Blend) -> usize) -> Result<Reply, End>)]
fn tell_count(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, out): (u32, Va), ask: fn(&Blend) -> usize) -> Result<Reply, End> {
    objects::tell(ctx, api, handle, out, |brush: &Brush| match brush {
        Brush::Line(line) => u32::try_from(ask(&line.blend)).map_err(|_| unsupported(api, GdiplusCase::ManyPoints)),
        Brush::Solid { .. } | Brush::Hatch { .. } => Err(unsupported(api, GdiplusCase::AnotherBrush)),
    })
}

/// ポインタ `handle` の線のグラデーションを `change` で変える。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの、他の種類の筆なら `AnotherBrush`
/// - 後: NULL なら InvalidParameter、`change` が拒めばその状態、他は変えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, F) -> Result<Reply, End>)]
fn change_line<F: FnOnce(&mut Line) -> Result<(), Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, change: F) -> Result<Reply, End> {
    let status = match objects::held_mut::<Brush>(ctx, api, handle)? {
        Ok(Brush::Line(line)) => change(line).err().unwrap_or(Status::Ok),
        Ok(Brush::Solid { .. } | Brush::Hatch { .. }) => return Err(unsupported(api, GdiplusCase::AnotherBrush)),
        Err(status) => status,
    };
    Ok(status.reply())
}

/// ポインタ `handle` の線のグラデーションについての `N` 個の 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`held_line`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, Va, fn(&Line) -> [u32; _]) -> Result<Reply, End>)]
fn tell_line<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va, ask: fn(&Line) -> [u32; N]) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let words = match held_line(ctx, api, handle)? {
        Ok(line) => ask(&line).map(u32::to_le_bytes),
        Err(status) => return Ok(status.reply()),
    };
    Ok(ctx.write_or_raise(out, words.as_flattened())?.err().unwrap_or(Status::Ok.reply()))
}

/// 線のグラデーション `line` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: `line` が `None` なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。書けなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
fn give_line(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, line: Option<Line>, out: Va) -> Result<Reply, End> {
    match line {
        Some(line) => objects::give_object(ctx, api, Brush::Line(line), out),
        None => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// 二点の間の線のグラデーションを作り、ポインタを出力先へ書く。引数は (始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先) で、数は `real` で読む。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。二点が近いか行列が作れなければ NULL を書いて OutOfMemory、他はポインタを書いて Ok。点を読めなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, u32, u32, u32, Va), fn(u32) -> Real) -> Result<Reply, End>)]
fn give_between(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (from, to, first, last, wrap, out): (Va, Va, u32, u32, u32, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if from.get() == 0 || to.get() == 0 || !rules::wraps(wrap) {
        return Ok(Status::InvalidParameter.reply());
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        Ok([memory.read_u32(from)?, memory.read_u32(from.wrapping_add(4))?, memory.read_u32(to)?, memory.read_u32(to.wrapping_add(4))?])
    })?;
    let [a, b, c, d] = match ctx.or_raise(read) {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    give_line(ctx, api, Line::from_points([Point { x: a, y: b }, Point { x: c, y: d }], [first, last], wrap), out)
}

/// 長方形 `rect` を `slant` (角と、長方形に合わせるか) で塗る線のグラデーションを作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。`slant` が `None` か長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok。長方形を読めなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va), fn(u32) -> Real, (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End>)]
fn give_slanted(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, out): (Va, Va), real: fn(u32) -> Real, (slant, colors, wrap): (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if rect.get() == 0 || !rules::wraps(wrap) {
        return Ok(Status::InvalidParameter.reply());
    }
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => rect.map(real),
        Err(reply) => return Ok(reply),
    };
    give_line(ctx, api, slant.and_then(|slant| Line::angled(rect, slant, colors, wrap)), out)
}

/// 筆の混ぜ方を、ゲストの二つの並び (値と位置) から `make` した混ぜ方に替える。引数は (筆, 値, 位置, 数)。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの、数が [`MOST_PAIRS`] より多ければ `ManyPoints`、kome の失敗なら `End`
/// - 後: どれかが NULL か数が 0 以下か `make` が拒めば InvalidParameter で何も変えない。他は替えて Ok。並びを読めなければ access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, (u32, Va, Va, i32), F) -> Result<Reply, End>)]
fn set_blend<F: FnOnce(Vec<(u32, Real)>) -> Result<Blend, Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values, places, count): (u32, Va, Va, i32), make: F) -> Result<Reply, End> {
    if brush == 0 || values.get() == 0 || places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Some(count) = some_pairs(count) else { return Ok(Status::InvalidParameter.reply()) };
    if count > MOST_PAIRS {
        return Err(unsupported(api, GdiplusCase::ManyPoints));
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut pairs = Vec::new();
        let (mut value, mut place) = (values, places);
        for _ in 0..count {
            pairs.push((memory.read_u32(value)?, Real::from_bits(memory.read_u32(place)?)));
            value = value.wrapping_add(4);
            place = place.wrapping_add(4);
        }
        Ok(pairs)
    })?;
    match ctx.or_raise(read) {
        Ok(pairs) => change_line(ctx, api, brush, |line| line.reblend(make(pairs))),
        Err(reply) => Ok(reply),
    }
}

/// 筆の混ぜ方から `pick` した二つの並び (値と位置) を、それぞれの出力先へ書く。引数は (筆, 値の出力先, 位置の出力先, 数)。
///
/// # 契約
/// - 拒む: [`held_line`] と `pick` の拒むもの、kome の失敗なら `End`
/// - 後: 筆か出力先が NULL か数が 0 以下なら InvalidParameter、他は値、位置の順に書いて `pick` の状態。空の並びの出力先には触れない。書けなければ access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, Va, i32), fn(&Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End>)]
fn give_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values_out, places_out, count): (u32, Va, Va, i32), pick: fn(&Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End> {
    if values_out.get() == 0 || places_out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let line = match held_line(ctx, api, brush)? {
        Ok(line) => line,
        Err(status) => return Ok(status.reply()),
    };
    let Some(room) = some_pairs(count) else { return Ok(Status::InvalidParameter.reply()) };
    let picked = pick(&line.blend, room)?;
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = values_out;
        for value in &picked.values {
            memory.write_u32(at, *value)?;
            at = at.wrapping_add(4);
        }
        at = places_out;
        for place in &picked.places {
            memory.write_u32(at, place.bits())?;
            at = at.wrapping_add(4);
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(written).err().unwrap_or(picked.status.reply()))
}

/// 混ぜ方を読む関数の答え。
struct Pairs {
    /// 状態。
    status: Status,
    /// 値の出力先へ書く並び。
    values: Vec<u32>,
    /// 位置の出力先へ書く並び。
    places: Vec<Real>,
}

impl Pairs {
    /// 何も書かずに `status` を返す答え。
    ///
    /// # 契約
    /// - 後: 二つの並びは空
    const fn none(status: Status) -> Pairs {
        Pairs { status, values: Vec::new(), places: Vec::new() }
    }

    /// GdipGetLineBlend の、数が `room` の出力先への答え。
    ///
    /// # 契約
    /// - 拒む: 色の並びなら `PresetFactors`
    /// - 後: 並びより短ければ InsufficientBuffer、他は係数と位置の並びと Ok。一つの係数には位置が無い @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Blend, usize) -> Result<Pairs, End>)]
    fn of_factors(blend: &Blend, room: usize) -> Result<Pairs, End> {
        match blend {
            Blend::Colors(_) => Err(unsupported("GdipGetLineBlend", GdiplusCase::PresetFactors)),
            Blend::One(factor) => Ok(Pairs { status: Status::Ok, values: vec![factor.bits()], places: Vec::new() }),
            Blend::Factors(pairs) if room < pairs.len() => Ok(Pairs::none(Status::InsufficientBuffer)),
            Blend::Factors(pairs) => {
                let (values, places) = pairs.iter().map(|(factor, place)| (factor.bits(), *place)).unzip();
                Ok(Pairs { status: Status::Ok, values, places })
            }
        }
    }

    /// GdipGetLinePresetBlend の、数が `room` の出力先への答え。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 並びより短ければ InsufficientBuffer、他は色と位置の並びと Ok。色の並びでなければ、色だけを書いて、数が 1 なら InvalidParameter、他は GenericError。Windows は出力先の残りへ確保したままの内容を写すので、ここでは 0 を並べる @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Blend, usize) -> Result<Pairs, End>)]
    fn of_colors(blend: &Blend, room: usize) -> Result<Pairs, End> {
        if room > MOST_PAIRS {
            return Err(unsupported("GdipGetLinePresetBlend", GdiplusCase::ManyPoints));
        }
        let Some(pairs) = blend.colors() else {
            let status = if room == 1 { Status::InvalidParameter } else { Status::GenericError };
            return Ok(Pairs { status, values: vec![0; room], places: Vec::new() });
        };
        if room < pairs.len() {
            return Ok(Pairs::none(Status::InsufficientBuffer));
        }
        let mut found = Pairs { status: Status::Ok, values: vec![0; room], places: vec![Real::ZERO; room] };
        for ((value, spot), (color, place)) in found.values.iter_mut().zip(&mut found.places).zip(pairs) {
            *value = *color;
            *spot = *place;
        }
        Ok(found)
    }
}

/// `GdipCreateLineBrush(始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_between`] の拒むもの
/// - 後: [`give_between`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrush", args, Real::from_bits)
}

/// `GdipCreateLineBrushI(整数の始めの点, 整数の終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_between`] の拒むもの
/// - 後: [`give_between`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush_i(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrushI", args, whole)
}

/// `GdipCreateLineBrushFromRect(長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, u32, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, u32, u32, u32, u32, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRect", (rect, out), Real::from_bits, (rules::mode_angle(mode).map(|angle| (angle, true)), [first, last], wrap))
}

/// `GdipCreateLineBrushFromRectI(整数の長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, u32, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, u32, u32, u32, u32, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectI", (rect, out), whole, (rules::mode_angle(mode).map(|angle| (angle, true)), [first, last], wrap))
}

/// `GdipCreateLineBrushFromRectWithAngle(長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, u32, u32, Real, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_with_angle(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, u32, u32, Real, u32, u32, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngle", (rect, out), Real::from_bits, (Some((angle, scalable != 0)), [first, last], wrap))
}

/// `GdipCreateLineBrushFromRectWithAngleI(整数の長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, u32, u32, Real, u32, u32, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_with_angle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, u32, u32, Real, u32, u32, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngleI", (rect, out), whole, (Some((angle, scalable != 0)), [first, last], wrap))
}

/// `GdipGetLineRect(筆, 四つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_line`] の拒むもの
/// - 後: [`tell_line`] の答えで、長方形の x、y、幅、高さ @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_line(ctx, "GdipGetLineRect", brush, out, |line| line.rect.map(Real::bits))
}

/// `GdipGetLineRectI(筆, 四つの INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_line`] の拒むもの
/// - 後: [`tell_line`] の答えで、長方形の x、y、幅、高さを [`Real::to_int`] で丸めた数 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_line(ctx, "GdipGetLineRectI", brush, out, |line| line.rect.map(Real::to_int))
}

/// `GdipGetLineColors(筆, 二つの色の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_line`] の拒むもの
/// - 後: [`tell_line`] の答えで、始めと終わりの色 (ARGB) @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_line(ctx, "GdipGetLineColors", brush, out, |line| line.colors)
}

/// `GdipGetLineGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_line`] の拒むもの
/// - 後: [`tell_line`] の答えで、渡された BOOL のまま @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_line(ctx, "GdipGetLineGammaCorrection", brush, out, |line| [line.gamma])
}

/// `GdipGetLineWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_line`] の拒むもの
/// - 後: [`tell_line`] の答えで、塗り方の番号 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_line(ctx, "GdipGetLineWrapMode", brush, out, |line| [line.wrap])
}

/// `GdipGetLineBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、係数の並びの数。色の並びを持つ筆ではその数 @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_count(ctx, "GdipGetLineBlendCount", (brush, out), Blend::count)
}

/// `GdipGetLinePresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、色の並びの数。持たなければ 0 @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_line_preset_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (u32, Va)) -> Result<Reply, End> {
    tell_count(ctx, "GdipGetLinePresetBlendCount", (brush, out), |blend| blend.colors().map_or(0, <[_]>::len))
}

/// `GdipSetLineColors(筆, 始めの色, 終わりの色)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、二つの色を替える @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, first, last): (u32, u32, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipSetLineColors", brush, |line| {
        line.colors = [first, last];
        Ok(())
    })
}

/// `GdipSetLineGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、ガンマの直しを替える @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32)) -> Result<Reply, End>)]
fn set_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, gamma): (u32, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipSetLineGammaCorrection", brush, |line| {
        line.gamma = gamma;
        Ok(())
    })
}

/// `GdipSetLineWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、塗り方を [`Line::rewrap`] で替える @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32)) -> Result<Reply, End>)]
fn set_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (u32, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipSetLineWrapMode", brush, |line| line.rewrap(wrap))
}

/// `GdipSetLineLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、混ぜ方を [`Blend::triangle`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real)) -> Result<Reply, End>)]
fn set_line_linear_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (u32, Real, Real)) -> Result<Reply, End> {
    change_line(ctx, "GdipSetLineLinearBlend", brush, |line| line.reblend(Blend::triangle(focus, scale)))
}

/// `GdipSetLineSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、混ぜ方を [`Blend::sigma`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real)) -> Result<Reply, End>)]
fn set_line_sigma_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (u32, Real, Real)) -> Result<Reply, End> {
    change_line(ctx, "GdipSetLineSigmaBlend", brush, |line| line.reblend(Blend::sigma(focus, scale)))
}

/// `GdipResetLineTransform(筆)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、行列を恒等にする @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn reset_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (u32,)) -> Result<Reply, End> {
    change_line(ctx, "GdipResetLineTransform", brush, |line| {
        line.matrix = Matrix::IDENTITY;
        Ok(())
    })
}

/// `GdipTranslateLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、移動を掛ける。順が 0 でも 1 でもなければ InvalidParameter @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, u32)) -> Result<Reply, End>)]
fn translate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (u32, Real, Real, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipTranslateLineTransform", brush, |line| line.turn(order, |matrix, order| matrix.translated(x, y, order)))
}

/// `GdipScaleLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、倍率を掛ける。順が 0 でも 1 でもなければ InvalidParameter @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, u32)) -> Result<Reply, End>)]
fn scale_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (u32, Real, Real, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipScaleLineTransform", brush, |line| line.turn(order, |matrix, order| matrix.scaled(x, y, order)))
}

/// `GdipRotateLineTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`change_line`] の拒むもの
/// - 後: [`change_line`] の答えで、回転を掛ける。順が 0 でも 1 でもなければ InvalidParameter @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, u32)) -> Result<Reply, End>)]
fn rotate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (u32, Real, u32)) -> Result<Reply, End> {
    change_line(ctx, "GdipRotateLineTransform", brush, |line| line.turn(order, |matrix, order| matrix.rotated(angle, order)))
}

/// `GdipSetLineBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`set_blend`] の拒むもの
/// - 後: [`set_blend`] の答えで、混ぜ方を [`Blend::of_factors`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va, i32)) -> Result<Reply, End>)]
fn set_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, factors, places, count): (u32, Va, Va, i32)) -> Result<Reply, End> {
    set_blend(ctx, "GdipSetLineBlend", (brush, factors, places, count), |pairs| {
        Blend::of_factors(pairs.into_iter().map(|(factor, place)| (Real::from_bits(factor), place)).collect())
    })
}

/// `GdipSetLinePresetBlend(筆, 色, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`set_blend`] の拒むもの
/// - 後: [`set_blend`] の答えで、混ぜ方を [`Blend::of_colors`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va, i32)) -> Result<Reply, End>)]
fn set_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, places, count): (u32, Va, Va, i32)) -> Result<Reply, End> {
    set_blend(ctx, "GdipSetLinePresetBlend", (brush, colors, places, count), Blend::of_colors)
}

/// `GdipGetLineBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_factors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va, i32)) -> Result<Reply, End>)]
fn get_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (u32, Va, Va, i32)) -> Result<Reply, End> {
    give_blend(ctx, "GdipGetLineBlend", out, Pairs::of_factors)
}

/// `GdipGetLinePresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_colors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va, i32)) -> Result<Reply, End>)]
fn get_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (u32, Va, Va, i32)) -> Result<Reply, End> {
    give_blend(ctx, "GdipGetLinePresetBlend", out, Pairs::of_colors)
}

/// `GdipGetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`held_line`] の拒むもの、[`objects::held_mut`] の拒むもの
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を筆の行列に替えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32)) -> Result<Reply, End>)]
fn get_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, matrix): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdipGetLineTransform";
    let line = match held_line(ctx, API, brush)? {
        Ok(line) => line,
        Err(status) => return Ok(status.reply()),
    };
    match objects::held_mut::<Matrix>(ctx, API, matrix)? {
        Ok(matrix) => {
            *matrix = line.matrix;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`change_line`] の拒むもの
/// - 後: 筆か行列が NULL か、逆の無い行列なら InvalidParameter で何も変えない。他は筆の行列を替えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32)) -> Result<Reply, End>)]
fn set_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, matrix): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdipSetLineTransform";
    match objects::held_object::<Matrix>(ctx, API, matrix)? {
        Ok(matrix) => change_line(ctx, API, brush, |line| line.multiply(&matrix, |_, by| *by)),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipMultiplyLineTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`change_line`] の拒むもの
/// - 後: 行列が NULL なら筆によらず何もせずに Ok、筆が NULL か逆の無い行列なら InvalidParameter で何も変えない。他は行列を掛けて Ok。順は 0 の他の全ての値で後 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, u32)) -> Result<Reply, End>)]
fn multiply_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, matrix, order): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdipMultiplyLineTransform";
    if matrix == 0 {
        return Ok(Status::Ok.reply());
    }
    let order = if order == 0 { Order::Prepend } else { Order::Append };
    match objects::held_object::<Matrix>(ctx, API, matrix)? {
        Ok(matrix) => change_line(ctx, API, brush, |line| line.multiply(&matrix, |own, by| own.multiplied(by, order))),
        Err(status) => Ok(status.reply()),
    }
}
