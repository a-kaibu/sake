//! 効果を作り、引数を読み書きし、消す関数。

use sake_gdiplus_rules::effect::{Blur, Named, named};
use sake_gdiplus_rules::status::Status;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, GpEffect};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{GuidValue, HandleOut};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held};

#[cfg(test)]
mod tests;

/// ぼかしの引数の大きさ。
const SIZE: u32 = 8;

/// 効果の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 効果の表。
    pub effects: &'a mut BTreeMap<u32, Blur>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

fn unmeasured() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredEffect.into())
}

/// `GdipCreateEffect(GUID, 出力先)`。
///
/// # 契約
/// - 拒む: ぼかしでない GDI+ の効果は `UnmeasuredEffect`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 出力先が NULL なら InvalidParameter、GDI+ に無い GUID は Win32Error で出力先に触れない。他は半径 10 のぼかしを渡して Ok @test(sake_gdiplus_core::effect::calls::tests::an_effect_keeps_its_parameters)
pub fn create_effect(mut state: State<'_>, (guid, out): (GuidValue, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let words = match guid {
        GuidValue::Words(words) => words,
        GuidValue::At(at) => state.guest.words::<4>(at)?,
    };
    let bytes = words.map(u32::to_le_bytes);
    match named(std::array::from_fn(|at| bytes.as_flattened().get(at).copied().absent(Absent::PastEnd, 0))) {
        Named::Blur => give_to(Shelf { made: state.made, table: state.effects }, &mut state.guest, Blur::default(), out),
        Named::Other => Err(unmeasured()),
        Named::Unknown => Ok(answer(Status::Win32Error)),
    }
}

/// `GdipDeleteEffect(効果)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: NULL なら InvalidParameter、他は消して Ok @test(sake_gdiplus_core::effect::calls::tests::an_effect_keeps_its_parameters)
pub fn delete_effect(state: State<'_>, (effect,): (GpEffect,)) -> Result<Answer, Halt> {
    match held(state.effects, effect.0)? {
        Ok(_) => {
            state.effects.remove(&effect.0);
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipGetEffectParameterSize(効果, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: どちらかが NULL なら InvalidParameter、他は 8 を書いて Ok @test(sake_gdiplus_core::effect::calls::tests::an_effect_keeps_its_parameters)
pub fn get_effect_parameter_size(mut state: State<'_>, (effect, out): (GpEffect, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Err(status) = held(state.effects, effect.0)? {
        return Ok(answer(status));
    }
    state.guest.write(out, &SIZE.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetEffectParameters(効果, 大きさ, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、読み書きできなければ access violation
/// - 後: どれかが NULL か、大きさが 8 未満なら InvalidParameter で出力先に触れない。他は引数の 8 バイトを書いて Ok @test(sake_gdiplus_core::effect::calls::tests::an_effect_keeps_its_parameters)
pub fn get_effect_parameters(mut state: State<'_>, (effect, size, out): (GpEffect, Va, Va)) -> Result<Answer, Halt> {
    if size.get() == 0 || out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let params = match held(state.effects, effect.0)? {
        Ok(params) => *params,
        Err(status) => return Ok(answer(status)),
    };
    let [room] = state.guest.words::<1>(size)?;
    if room < SIZE {
        return Ok(answer(Status::InvalidParameter));
    }
    let words = params.words().map(u32::to_le_bytes);
    state.guest.write(out, words.as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipSetEffectParameters(効果, 引数, 大きさ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、読めなければ access violation
/// - 後: どれかが NULL か、大きさが 8 でないか、半径が 0 から 256 でなければ InvalidParameter で変えない。他は引数を替えて Ok @test(sake_gdiplus_core::effect::calls::tests::an_effect_keeps_its_parameters)
pub fn set_effect_parameters(mut state: State<'_>, (effect, params, size): (GpEffect, Va, DataLength)) -> Result<Answer, Halt> {
    if params.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Err(status) = held(state.effects, effect.0)? {
        return Ok(answer(status));
    }
    if size.0 != SIZE {
        return Ok(answer(Status::InvalidParameter));
    }
    let [radius, expand] = state.guest.words::<2>(params)?;
    let Some(blur) = Blur { radius, expand }.checked() else { return Ok(answer(Status::InvalidParameter)) };
    state.effects.insert(effect.0, blur);
    Ok(answer(Status::Ok))
}
