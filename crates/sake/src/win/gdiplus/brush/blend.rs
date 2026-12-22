//! グラデーションの筆の混ぜ方と、それを読み書きする関数の共通の部分。
//!
//! 線のグラデーションは並びをそのまま持ち、道のグラデーションは裏返して ([`Blend::through_mirror`]) 持つ。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::brush::kind::{Kind, change_kind, held_kind};
use crate::win::gdiplus::objects;
use crate::win::gdiplus::real::{Double, Real, bell};
use crate::win::gdiplus::status::Status;

/// 混ぜ方の並びの長さの上限 (256 MiB)。これより長い並びの写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_PAIRS: usize = 0x0200_0000;
/// 並びの端の位置の、0 と 1 からの差の境 (2^-23)。
const SLIP: Real = Real::from_bits(0x3400_0000);
/// 255。
const LAST_STEP: Real = Real::from_bits(0x437f_0000);

/// グラデーションの筆の色の混ぜ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) enum Blend {
    /// 位置を持たない一つの係数。
    One(Real),
    /// 係数と位置の並び (二つ以上)。
    Factors(Vec<(Real, Real)>),
    /// 色と位置の並び (二つ以上)。筆の色の代わりに使う。
    Colors(Vec<(u32, Real)>),
}

/// 混ぜ方を持つ筆の種類。
pub(super) trait Blended: Kind {
    /// 混ぜ方。
    ///
    /// # 契約
    /// - 後: 読む関数が答える混ぜ方
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> &Blend)]
    fn blend(&self) -> &Blend;
    /// 混ぜ方を `blend` に替える。
    ///
    /// # 契約
    /// - 後: 混ぜ方だけが替わる
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, Blend))]
    fn set_blend(&mut self, blend: Blend);
}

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

/// 並び `pairs` の端の位置が 0 と 1 か。
///
/// # 契約
/// - 後: 初めの位置の 0 との差と、終わりの位置の 1 との差の大きさが、どちらも [`SLIP`] より大きくなければ真 (NaN も真)。間の位置は確かめない @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&[(T, Real)]) -> bool)]
fn spans<T>(pairs: &[(T, Real)]) -> bool {
    let off = |pair: Option<&(T, Real)>, end: Real| pair.is_some_and(|(_, place)| SLIP.below((*place - end).abs()));
    !off(pairs.first(), Real::ZERO) && !off(pairs.last(), Real::ONE)
}

impl Blend {
    /// 係数と位置の並び `pairs` の混ぜ方 (GdipSetLineBlend)。
    ///
    /// # 契約
    /// - 拒む: 並びが空か、二つ以上で端の位置が 0 と 1 でなければ InvalidParameter @kani(gdiplus_line_short_blends)
    /// - 後: 一つなら位置を捨てる。値は確かめない @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub(super) fn of_factors(pairs: Vec<(Real, Real)>) -> Result<Blend, Status> {
        match pairs.as_slice() {
            [(factor, _)] => Ok(Blend::One(*factor)),
            [_, _, ..] if spans(&pairs) => Ok(Blend::Factors(pairs)),
            [] | [_, _, ..] => Err(Status::InvalidParameter),
        }
    }

    /// 係数のビット列と位置の並び `pairs` の混ぜ方。
    ///
    /// # 契約
    /// - 拒む: [`Blend::of_factors`] の拒むもの
    /// - 後: [`Blend::of_factors`] の答え
    ///
    /// 篩型で絞らない: 係数はゲストの値でどの値でも
    #[flux_rs::spec(fn(Vec<(u32, Real)>) -> Result<Blend, Status>)]
    pub(super) fn of_factor_words(pairs: Vec<(u32, Real)>) -> Result<Blend, Status> {
        Blend::of_factors(pairs.into_iter().map(|(factor, place)| (Real::from_bits(factor), place)).collect())
    }

    /// 色と位置の並び `pairs` の混ぜ方 (GdipSetLinePresetBlend)。
    ///
    /// # 契約
    /// - 拒む: 並びが二つより短いか、端の位置が 0 と 1 でなければ InvalidParameter @kani(gdiplus_line_short_blends)
    /// - 後: その並び @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色と位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(Vec<(u32, Real)>) -> Result<Blend, Status>)]
    pub(super) fn of_colors(pairs: Vec<(u32, Real)>) -> Result<Blend, Status> {
        if pairs.len() >= 2 && spans(&pairs) { Ok(Blend::Colors(pairs)) } else { Err(Status::InvalidParameter) }
    }

    /// `focus` で高さ `scale` になり、両端で 0 になる三角の混ぜ方 (GdipSetLineLinearBlend)。
    ///
    /// # 契約
    /// - 拒む: `focus` か `scale` が 0 より小さいか 1 より大きければ InvalidParameter
    /// - 後: `focus` が端なら二つ、他は三つの並び。NaN の `focus` は 0 と同じ @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub(super) fn triangle(focus: Real, scale: Real) -> Result<Blend, Status> {
        let pairs = match Focus::of(focus, scale)? {
            Focus::Start => vec![(scale, Real::ZERO), (Real::ZERO, Real::ONE)],
            Focus::End => vec![(Real::ZERO, Real::ZERO), (scale, Real::ONE)],
            Focus::Within => vec![(Real::ZERO, Real::ZERO), (scale, focus), (Real::ZERO, Real::ONE)],
        };
        Ok(Blend::Factors(pairs))
    }

    /// `focus` で高さ `scale` になる釣鐘の混ぜ方 (GdipSetLineSigmaBlend)。
    ///
    /// # 契約
    /// - 拒む: `focus` か `scale` が 0 より小さいか 1 より大きければ InvalidParameter
    /// - 後: `focus` が端なら片側の 256、他は両側の 511 の並び。NaN の `focus` は 0 と同じ @test(sake::guests gdipblend::the_default_host_matches_windows)
    pub(super) fn sigma(focus: Real, scale: Real) -> Result<Blend, Status> {
        let share = |step: u8| Real::from_int(i32::from(step)) / LAST_STEP;
        let rising = |step: u8| scale * bell(step);
        let falling = |step: u8| scale * bell(u8::MAX.saturating_sub(step));
        let pairs = match Focus::of(focus, scale)? {
            Focus::Start => (0..=u8::MAX).map(|step| (falling(step), share(step))).collect(),
            Focus::End => (0..=u8::MAX).map(|step| (rising(step), share(step))).collect(),
            Focus::Within => {
                let before = (0..u8::MAX).map(|step| (rising(step), focus * Real::from_int(i32::from(step)) / LAST_STEP));
                before.chain((0..=u8::MAX).map(|step| (falling(step), past(focus, step)))).collect()
            }
        };
        Ok(Blend::Factors(pairs))
    }

    /// 並びの数 (GdipGetLineBlendCount)。
    ///
    /// # 契約
    /// - 後: 一つの係数は 1、他は並びの長さ @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの渡した長さ
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(super) const fn count(&self) -> usize {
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
    pub(super) fn colors(&self) -> Option<&[(u32, Real)]> {
        match self {
            Blend::Colors(pairs) => Some(pairs),
            Blend::One(_) | Blend::Factors(_) => None,
        }
    }

    /// 裏返して持ち、読むときにまた裏返した混ぜ方 (道のグラデーション)。
    ///
    /// Windows は並びを逆の順に、位置と係数を 1 から引いて持ち、読むときに同じ計算で戻す。1 から二度引くと、1 の近くにない細かい桁と -0 が
    /// 落ちる。
    ///
    /// # 契約
    /// - 後: 位置と係数を 1 から二度引いた並び。色と、一つだけの係数はそのまま @test(sake::guests gdippgblend::the_default_host_matches_windows)
    pub(super) fn through_mirror(self) -> Blend {
        let twice = |value: Real| Real::ONE - (Real::ONE - value);
        match self {
            Blend::One(factor) => Blend::One(factor),
            Blend::Factors(pairs) => Blend::Factors(pairs.into_iter().map(|(factor, place)| (twice(factor), twice(place))).collect()),
            Blend::Colors(pairs) => Blend::Colors(pairs.into_iter().map(|(color, place)| (color, twice(place))).collect()),
        }
    }
}

/// `focus` から 1 までを 255 に分けた `step` 番目の位置。
///
/// # 契約
/// - 後: 倍精度で計算して単精度に丸めた位置。`step` が 0 なら `focus`、255 なら 1 @test(sake::guests gdipblend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 割る数は 0 でない定数
#[flux_rs::spec(fn(Real, u8) -> Real)]
fn past(focus: Real, step: u8) -> Real {
    let start = Double::of(focus);
    let step = Double::of(Real::from_int(i32::from(step))) / Double::of(LAST_STEP);
    (start + (Double::ONE + -start) * step).real()
}

/// 混ぜ方の頂の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Focus {
    /// 始め (0)。
    Start,
    /// 終わり (1)。
    End,
    /// 間。
    Within,
}

impl Focus {
    /// 頂の場所 `focus`。高さ `scale` も確かめる。
    ///
    /// # 契約
    /// - 拒む: どちらかが 0 より小さいか 1 より大きければ InvalidParameter @kani(gdiplus_line_focus)
    /// - 後: 0・-0・NaN は始め、1 は終わり、他は間
    pub(super) const fn of(focus: Real, scale: Real) -> Result<Focus, Status> {
        if focus.below(Real::ZERO) || Real::ONE.below(focus) || scale.below(Real::ZERO) || Real::ONE.below(scale) {
            return Err(Status::InvalidParameter);
        }
        if focus.equals(Real::ONE) {
            Ok(Focus::End)
        } else if Real::ZERO.below(focus) {
            Ok(Focus::Within)
        } else {
            Ok(Focus::Start)
        }
    }
}

/// 筆の混ぜ方を、ゲストの二つの並び (値と位置) から `make` した混ぜ方に替える。引数は (筆, 値, 位置, 数)。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの、数が [`MOST_PAIRS`] より多ければ `ManyPoints`、kome の失敗なら `End`
/// - 後: 筆か値が NULL か数が 0 以下か `make` が拒めば InvalidParameter で何も変えない。他は替えて Ok。並びを読めなければ (位置が NULL でも) access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn<K, F>(&mut Ctx<Gdiplus>, &str, (u32, Va, Va, i32), F) -> Result<Reply, End>)]
pub(super) fn replace_blend<K: Blended, F: FnOnce(Vec<(u32, Real)>) -> Result<Blend, Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values, places, count): (u32, Va, Va, i32), make: F) -> Result<Reply, End> {
    if brush == 0 || values.get() == 0 {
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
        Ok(pairs) => reshape_blend::<K>(ctx, api, brush, make(pairs)),
        Err(reply) => Ok(reply),
    }
}

/// 筆の混ぜ方を `blend` に替える。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、`blend` が状態ならその状態で何も変えない。他は混ぜ方だけを替えて Ok @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, u32, Result<Blend, Status>) -> Result<Reply, End>)]
pub(super) fn reshape_blend<K: Blended>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, brush: u32, blend: Result<Blend, Status>) -> Result<Reply, End> {
    change_kind(ctx, api, brush, |part: &mut K| {
        part.set_blend(blend?);
        Ok(())
    })
}

/// 筆の混ぜ方から `pick` した二つの並び (値と位置) を、それぞれの出力先へ書く。引数は (筆, 値の出力先, 位置の出力先, 数)。
///
/// # 契約
/// - 拒む: [`held_kind`] と `pick` の拒むもの、kome の失敗なら `End`
/// - 後: 筆か出力先が NULL か数が 0 以下なら InvalidParameter、他は値、位置の順に書いて `pick` の状態。空の並びの出力先には触れない。書けなければ access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, (u32, Va, Va, i32), fn(&str, &Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End>)]
pub(super) fn give_blend<K: Blended>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values_out, places_out, count): (u32, Va, Va, i32), pick: fn(&'static str, &Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End> {
    if values_out.get() == 0 || places_out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<K>(ctx, api, brush)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let Some(room) = some_pairs(count) else { return Ok(Status::InvalidParameter.reply()) };
    let picked = pick(api, part.blend(), room)?;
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

/// ポインタ `handle` の`K` の筆の混ぜ方についての数 `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの、他の種類の筆なら `AnotherBrush`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は数を書いて Ok。書けなければ access violation @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(&Blend) -> usize) -> Result<Reply, End>)]
pub(super) fn tell_count<K: Blended>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, out): (u32, Va), ask: fn(&Blend) -> usize) -> Result<Reply, End> {
    objects::tell(ctx, api, handle, out, |brush: &Brush| match K::part(brush) {
        Some(part) => u32::try_from(ask(part.blend())).map_err(|_| unsupported(api, GdiplusCase::ManyPoints)),
        None => Err(unsupported(api, GdiplusCase::AnotherBrush)),
    })
}

/// 混ぜ方を読む関数の答え。
pub(super) struct Pairs {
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

    /// GdipGet..Blend の、数が `room` の出力先への答え。
    ///
    /// # 契約
    /// - 拒む: 出力先より長くない色の並びなら `PresetFactors` (Windows は NULL の並びを読んで落ちる)
    /// - 後: 並びより短ければ InsufficientBuffer、他は係数と位置の並びと Ok。一つの係数には位置が無い @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&str, &Blend, usize) -> Result<Pairs, End>)]
    pub(super) fn of_factors(api: &'static str, blend: &Blend, room: usize) -> Result<Pairs, End> {
        match blend {
            Blend::Colors(pairs) if room < pairs.len() => Ok(Pairs::none(Status::InsufficientBuffer)),
            Blend::Colors(_) => Err(unsupported(api, GdiplusCase::PresetFactors)),
            Blend::One(factor) => Ok(Pairs { status: Status::Ok, values: vec![factor.bits()], places: Vec::new() }),
            Blend::Factors(pairs) if room < pairs.len() => Ok(Pairs::none(Status::InsufficientBuffer)),
            Blend::Factors(pairs) => {
                let (values, places) = pairs.iter().map(|(factor, place)| (factor.bits(), *place)).unzip();
                Ok(Pairs { status: Status::Ok, values, places })
            }
        }
    }

    /// 色の並びを持たない筆への、色の並びを読む関数の答え。
    ///
    /// Windows は確保したままの内容を色の出力先へ写す。その値は決まらないので、ここでは 0 を並べる。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 色だけを `room` 個書き、数が 1 なら InvalidParameter、他は GenericError @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&str, usize) -> Result<Pairs, End>)]
    fn unheld(api: &'static str, room: usize) -> Result<Pairs, End> {
        if room > MOST_PAIRS {
            return Err(unsupported(api, GdiplusCase::ManyPoints));
        }
        let status = if room == 1 { Status::InvalidParameter } else { Status::GenericError };
        Ok(Pairs { status, values: vec![0; room], places: Vec::new() })
    }

    /// GdipGetLinePresetBlend の、数が `room` の出力先への答え。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 並びより短ければ InsufficientBuffer、他は色と位置の並びと、残りを埋める 0 (Windows は確保したままの内容を写す) と Ok。色の並びでなければ [`Pairs::unheld`] @test(sake::guests gdipblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&str, &Blend, usize) -> Result<Pairs, End>)]
    pub(super) fn of_colors(api: &'static str, blend: &Blend, room: usize) -> Result<Pairs, End> {
        let mut found = Pairs::unheld(api, room)?;
        let Some(pairs) = blend.colors() else { return Ok(found) };
        if room < pairs.len() {
            return Ok(Pairs::none(Status::InsufficientBuffer));
        }
        found.status = Status::Ok;
        found.places = vec![Real::ZERO; room];
        for ((value, spot), (color, place)) in found.values.iter_mut().zip(&mut found.places).zip(pairs) {
            *value = *color;
            *spot = *place;
        }
        Ok(found)
    }

    /// GdipGetPathGradientPresetBlend の、数が `room` の出力先への答え。
    ///
    /// 並びを裏返して持つので、出力先は並びの終わりから埋まる。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 数が 1 か、色の並びでなければ [`Pairs::unheld`]。他は並びの終わりの `room` 個と Ok で、並びより長ければ始めを 0 で埋める (Windows は確保したままの内容を写す) @test(sake::guests gdippgblend::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&str, &Blend, usize) -> Result<Pairs, End>)]
    pub(super) fn of_last_colors(api: &'static str, blend: &Blend, room: usize) -> Result<Pairs, End> {
        let mut found = Pairs::unheld(api, room)?;
        let Some(pairs) = blend.colors() else { return Ok(found) };
        if room < 2 {
            return Ok(found);
        }
        found.status = Status::Ok;
        found.places = vec![Real::ZERO; room];
        for ((value, spot), (color, place)) in found.values.iter_mut().zip(&mut found.places).rev().zip(pairs.iter().rev()) {
            *value = *color;
            *spot = *place;
        }
        Ok(found)
    }
}
