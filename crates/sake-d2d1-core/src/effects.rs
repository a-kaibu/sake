//! エフェクト (ID2D1Effect): Flood と ColorMatrix。出力の画像はエフェクトと同じ参照の数を持つ別のポインタ
//! (guest/d2deffect.golden)。

use sake_save::Save;
use sake_vector::effect::Recolor;
use sake_vector::real::Real;
use sake_winapi::args::{Capacity, ComObject, EnumNumber, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::interfaces::{Class, Face};
use crate::unknown::{Faces, Showing};

#[cfg(test)]
mod tests;

/// CLSID_D2D1Flood。
const FLOOD: u128 = 0xF238_F68D_0750_CF94_4D8E_AE69_61C2_3C20;
/// CLSID_D2D1ColorMatrix。
const COLOR_MATRIX: u128 = 0x11AE_5361_BBB4_2D85_47DF_641C_921F_03D6;

/// 作ったエフェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// 一色で限りなく塗る。赤、緑、青、透け。
    Flood([Real; 4]),
    /// 入力の画素の色を行列で変える。
    ColorMatrix {
        /// 行列。
        matrix: Recolor,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
}

impl Effect {
    /// CLSID のエフェクトの、作ったときの値。測っていない CLSID は `None`。
    ///
    /// # 契約
    /// - 後: Flood は不透明な黒、ColorMatrix は色を変えない行列で入力は無し @test(sake_d2d1_core::effects::tests::effects_start_with_their_defaults) @test(sake::guests d2deffect::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(clsid: [u8; 16]) -> Option<Effect> {
        match u128::from_le_bytes(clsid) {
            FLOOD => Some(Effect::Flood([Real::ZERO, Real::ZERO, Real::ZERO, Real::ONE])),
            COLOR_MATRIX => Some(Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 }),
            _ => None,
        }
    }

    /// 参照を持つ入力。
    ///
    /// # 契約
    /// - 後: 入力を持つ ColorMatrix だけがそのポインタ @test(sake_d2d1_core::effects::tests::only_bound_matrices_hold_an_input)
    #[must_use]
    pub const fn input(&self) -> Option<u32> {
        match self {
            Effect::ColorMatrix { input, .. } if *input != 0 => Some(*input),
            Effect::Flood(_) | Effect::ColorMatrix { .. } => None,
        }
    }
}

/// エフェクトを番地で引く。
pub trait Effects {
    /// 番地 `at` の物のエフェクト (どの面のポインタでも)。
    fn effect(&mut self, at: u32) -> Option<&mut Effect>;
}

/// SetValue の借りる状態。
pub struct Tuning<'a> {
    /// エフェクト。
    pub effects: &'a mut dyn Effects,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ID2D1Properties::SetValue。
///
/// # 契約
/// - 拒む: エフェクトでないか、0 番でない値か、型の指定か、大きさの違う値か、有限でない行列
/// - 後: Flood は色、ColorMatrix は行列を覚えて S_OK @test(sake_d2d1_core::effects::tests::values_are_checked_and_kept) @test(sake::guests d2deffect::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読めないメモリ。
pub fn set_value(mut tuning: Tuning<'_>, (this, index, kind, data, size): (ComObject, Index, EnumNumber, Va, Capacity)) -> Result<Answer, Halt> {
    given(&[data])?;
    let held = *tuning.effects.effect(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    if index.0 != 0 || kind.0 != 0 {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    let made = match held {
        Effect::Flood(_) => colored(&mut tuning.guest, data, size)?,
        Effect::ColorMatrix { input, .. } => recoloring(&mut tuning.guest, (data, size), input)?,
    };
    *tuning.effects.effect(this.0).ok_or_else(|| refused(D2d1Case::NotObject))? = made;
    Ok(Answer::new(0))
}

/// 番地 `data` の色を持つ Flood。
fn colored(guest: &mut Guest<'_>, data: Va, size: Capacity) -> Result<Effect, Halt> {
    if size.0 != 16 {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    Ok(Effect::Flood(words::<4>(guest, data)?.map(Real::from_bits)))
}

/// 番地 `data` の行列を持つ、入力が `input` の ColorMatrix。
fn recoloring(guest: &mut Guest<'_>, (data, size): (Va, Capacity), input: u32) -> Result<Effect, Halt> {
    if size.0 != 80 {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    let values = words::<20>(guest, data)?;
    let mut matrix = Recolor::IDENTITY;
    for (held, value) in matrix.0.iter_mut().flatten().zip(values) {
        *held = Real::from_bits(value);
    }
    if !matrix.is_finite() {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    Ok(Effect::ColorMatrix { matrix, input })
}

/// GetOutput の借りる状態。
pub struct Outputs<'a> {
    /// 物。
    pub objects: &'a mut dyn Faces,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

type Given = Result<Step<Showing, Va>, Halt>;

/// 出力のポインタ `address` の参照を増やして `out` に書く。
fn handed(outputs: &mut Outputs<'_>, out: Va, address: u32) -> Given {
    References::add_ref(outputs.objects, address)?;
    outputs.guest.write(out, &address.to_le_bytes())?;
    Ok(Step::Done(Answer::new(0)))
}

/// ID2D1Effect::GetOutput。
pub struct GetOutput;

impl Operation for GetOutput {
    type Args = (ComObject, Va);
    type State<'a> = Outputs<'a>;
    type Ask = Showing;
    type Next = Va;

    /// # 契約
    /// - 拒む: エフェクトでないか、NULL の出力先
    /// - 後: 出力の画像のポインタ (一つだけ) を書き、参照を一つ増やす @test(sake_d2d1_core::effects::tests::the_output_is_one_pointer) @test(sake::guests d2deffect::the_default_host_matches_windows)
    fn start(mut outputs: Outputs<'_>, (this, out): Self::Args) -> Given {
        given(&[out])?;
        if outputs.objects.class(this.0) != Some(Class::Effect) {
            return Err(refused(D2d1Case::NotObject));
        }
        match outputs.objects.face(this.0, Face::Output) {
            Some(address) => handed(&mut outputs, out, address),
            None => Ok(Step::Ask(Showing { this: this.0, class: Class::Effect, face: Face::Output }, out)),
        }
    }

    fn resume(mut outputs: Outputs<'_>, next: Va, address: u32) -> Given {
        handed(&mut outputs, next, address)
    }
}
