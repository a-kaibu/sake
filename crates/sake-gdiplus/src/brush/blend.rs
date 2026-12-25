//! グラデーションの筆の混ぜ方を読み書きする関数の共通の部分。混ぜ方の計算は [`sake_gdiplus_rules::blend`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{DataLength, GpBrush};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::brush::Brush;
use crate::brush::kind::{Kind, change_kind, held_kind};
use crate::objects;
use sake_vector::real::Real;
use sake_gdiplus_rules::blend::Blend;
use crate::status::{Answer, Status};

/// 混ぜ方の並びの長さの上限 (256 MiB)。これより長い並びの写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_PAIRS: usize = 0x0200_0000;

/// 混ぜ方を持つ筆の種類。
pub(super) trait Blended: Kind {
    /// 混ぜ方。
    fn blend(&self) -> &Blend;
    /// 混ぜ方を `blend` に替える。
    #[flux_rs::spec(fn(&mut Self, Blend))]
    fn set_blend(&mut self, blend: Blend);
}

/// ゲストの渡した並びの数 `count` (INT)。
#[flux_rs::spec(fn(i32) -> Option<usize{v: v > 0}>)]
fn some_pairs(count: i32) -> Option<usize> {
    match usize::try_from(count) {
        Ok(count) if count > 0 => Some(count),
        Ok(_) | Err(_) => None,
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
#[flux_rs::spec(fn<K, F>(&mut Ctx<Gdiplus>, &str, (GpBrush, Va, Va, DataLength), F) -> Result<Reply, End>)]
pub(super) fn replace_blend<K: Blended, F: FnOnce(Vec<(u32, Real)>) -> Result<Blend, Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values, places, count): (GpBrush, Va, Va, DataLength), make: F) -> Result<Reply, End> {
    if brush.0 == 0 || values.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Some(count) = some_pairs(count.0.cast_signed()) else { return Ok(Status::InvalidParameter.reply()) };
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
        Ok(pairs) => reshape_blend::<K>(ctx, api, brush.0, make(pairs)),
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
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, (GpBrush, Va, Va, DataLength), fn(&str, &Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End>)]
pub(super) fn give_blend<K: Blended>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, values_out, places_out, count): (GpBrush, Va, Va, DataLength), pick: fn(&'static str, &Blend, usize) -> Result<Pairs, End>) -> Result<Reply, End> {
    if values_out.get() == 0 || places_out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<K>(ctx, api, brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let Some(room) = some_pairs(count.0.cast_signed()) else { return Ok(Status::InvalidParameter.reply()) };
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
