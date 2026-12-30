//! グラデーションの筆の混ぜ方を読み書きする関数の共通の部分。混ぜ方の計算は [`sake_gdiplus_rules::blend`] にある。

use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::line::Line;
use sake_gdiplus_rules::path_gradient::PathGradient;
use sake_gdiplus_rules::status::Status;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, GpBrush};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Kind, State, change_kind, held_kind};
use crate::cases::GdiplusCase;
use crate::objects::{answer, held};

/// 混ぜ方の並びの長さの上限 (256 MiB)。これより長い並びの写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_PAIRS: usize = 0x0200_0000;

/// 混ぜ方を持つ筆の種類。
pub(super) trait Blended: Kind {
    /// 混ぜ方。
    fn blend(&self) -> &Blend;
    /// 混ぜ方を `blend` に替える。
    fn set_blend(&mut self, blend: Blend);
}

impl Blended for Line {
    fn blend(&self) -> &Blend {
        &self.blend
    }

    fn set_blend(&mut self, blend: Blend) {
        self.blend = blend;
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

/// ゲストの渡した並びの数 `count` (INT)。
fn some_pairs(count: DataLength) -> Option<usize> {
    match usize::try_from(count.0.cast_signed()) {
        Ok(count) if count > 0 => Some(count),
        Ok(_) | Err(_) => None,
    }
}

/// 筆の混ぜ方を `blend` に替える。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、`blend` が状態ならその状態で何も変えない。他は混ぜ方だけを替えて Ok
pub(super) fn reshape<K: Blended>(state: &mut State<'_>, brush: GpBrush, blend: Result<Blend, Status>) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut K| {
        part.set_blend(blend?);
        Ok(())
    })
}

/// 筆の混ぜ方を、ゲストの二つの並び (値と位置) から `make` した混ぜ方に替える。引数は (筆, 値, 位置, 数)。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの、数が [`MOST_PAIRS`] より多ければ `ManyPoints`
/// - 後: 筆か値が NULL か数が 0 以下か `make` が拒めば InvalidParameter で何も変えない。他は替えて Ok。並びを読めなければ (位置が NULL でも) access violation
pub(super) fn replace<K: Blended>(state: &mut State<'_>, (brush, values, places, count): (GpBrush, Va, Va, DataLength), make: impl FnOnce(Vec<(u32, Real)>) -> Result<Blend, Status>) -> Result<Answer, Halt> {
    if brush.0 == 0 || values.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let Some(count) = some_pairs(count) else { return Ok(answer(Status::InvalidParameter)) };
    if count > MOST_PAIRS {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let mut pairs = Vec::new();
    let (mut value, mut place) = (values, places);
    for _ in 0..count {
        let word = u32::from_le_bytes(state.guest.read::<4>(value)?);
        pairs.push((word, Real::from_bits(u32::from_le_bytes(state.guest.read::<4>(place)?))));
        value = value.wrapping_add(4);
        place = place.wrapping_add(4);
    }
    reshape::<K>(state, brush, make(pairs))
}

/// 筆の混ぜ方から `pick` した二つの並び (値と位置) を、それぞれの出力先へ書く。引数は (筆, 値の出力先, 位置の出力先, 数)。
///
/// # 契約
/// - 拒む: [`held_kind`] と `pick` の拒むもの
/// - 後: 筆か出力先が NULL か数が 0 以下なら InvalidParameter、他は値、位置の順に書いて `pick` の状態。空の並びの出力先には触れない。書けなければ access violation
pub(super) fn give<K: Blended>(state: &mut State<'_>, (brush, values_out, places_out, count): (GpBrush, Va, Va, DataLength), pick: fn(&Blend, usize) -> Result<Pairs, Halt>) -> Result<Answer, Halt> {
    if values_out.get() == 0 || places_out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let part = match held_kind::<K>(state.brushes, brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(answer(status)),
    };
    let Some(room) = some_pairs(count) else { return Ok(answer(Status::InvalidParameter)) };
    let picked = pick(part.blend(), room)?;
    let mut at = values_out;
    for value in &picked.values {
        state.guest.write(at, &value.to_le_bytes())?;
        at = at.wrapping_add(4);
    }
    at = places_out;
    for place in &picked.places {
        state.guest.write(at, &place.bits().to_le_bytes())?;
        at = at.wrapping_add(4);
    }
    Ok(answer(picked.status))
}

/// ポインタ `handle` の `K` の筆の混ぜ方についての数 `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は数を書いて Ok。書けなければ access violation
pub(super) fn tell_count<K: Blended>(state: &mut State<'_>, (brush, out): (GpBrush, Va), ask: fn(&Blend) -> usize) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let count = match held(state.brushes, brush.0)? {
        Ok(brush) => match K::part(brush) {
            Some(part) => u32::try_from(ask(part.blend())).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?,
            None => return Err(Halt::Refused(GdiplusCase::AnotherBrush.into())),
        },
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &count.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// 色の並びの数。持たなければ 0。
pub(super) fn colors_count(blend: &Blend) -> usize {
    blend.colors().map(<[_]>::len).absent(Absent::Unset, 0)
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
    /// - 後: 並びより短ければ InsufficientBuffer、他は係数と位置の並びと Ok。一つの係数には位置が無い
    pub(super) fn of_factors(blend: &Blend, room: usize) -> Result<Pairs, Halt> {
        match blend {
            Blend::Colors(pairs) if room < pairs.len() => Ok(Pairs::none(Status::InsufficientBuffer)),
            Blend::Colors(_) => Err(Halt::Refused(GdiplusCase::PresetFactors.into())),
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
    /// - 後: 色だけを `room` 個書き、数が 1 なら InvalidParameter、他は GenericError
    fn unheld(room: usize) -> Result<Pairs, Halt> {
        if room > MOST_PAIRS {
            return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
        }
        let status = if room == 1 { Status::InvalidParameter } else { Status::GenericError };
        Ok(Pairs { status, values: vec![0; room], places: Vec::new() })
    }

    /// GdipGetLinePresetBlend の、数が `room` の出力先への答え。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 並びより短ければ InsufficientBuffer、他は色と位置の並びと、残りを埋める 0 (Windows は確保したままの内容を写す) と Ok。色の並びでなければ [`Pairs::unheld`]
    pub(super) fn of_colors(blend: &Blend, room: usize) -> Result<Pairs, Halt> {
        let mut found = Pairs::unheld(room)?;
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

    /// GdipGetPathGradientPresetBlend の、数が `room` の出力先への答え。並びを裏返して持つので、出力先は並びの終わりから埋まる。
    ///
    /// # 契約
    /// - 拒む: 数が [`MOST_PAIRS`] より多ければ `ManyPoints`
    /// - 後: 数が 1 か、色の並びでなければ [`Pairs::unheld`]。他は並びの終わりの `room` 個と Ok で、並びより長ければ始めを 0 で埋める (Windows は確保したままの内容を写す)
    pub(super) fn of_last_colors(blend: &Blend, room: usize) -> Result<Pairs, Halt> {
        let mut found = Pairs::unheld(room)?;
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
