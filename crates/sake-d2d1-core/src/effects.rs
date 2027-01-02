//! エフェクト (ID2D1Effect)。出力の画像はエフェクトと同じ参照の数を持つ別のポインタ。
//!
//! Flood、ColorMatrix、Composite、Crop、2D アフィン変換、算術合成、色を変えるエフェクト (彩度、透明度、反転、灰色、色相の回転)、
//! Blend、透けの掛け外し、変換の関数、Tile、Border、Morphology、ConvolveMatrix
//! (guest/d2deffect.golden、d2dcompose.golden、d2daffine.golden、d2dfilter.golden、d2dtone.golden、d2dtransfer.golden、d2dtile.golden、d2dkernel.golden)。

use sake_save::Save;
use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;
use sake_vector::effect::blends::Blend;
use sake_vector::effect::neighborhood::Neighborhood;
use sake_vector::effect::noise::Turbulence;
use sake_vector::effect::shapes::{Warp, Scaling};
use sake_vector::effect::tones::Tone;
use sake_vector::effect::spread::Spread;
use sake_vector::effect::transfer::Transfer;
use sake_vector::real::Real;
use sake_winapi::args::{Capacity, ComObject, EnumNumber, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, refused};
use crate::interfaces::{Class, Face};
use crate::unknown::{Faces, Showing};

mod classes;
mod inputs;
mod neighbors;
mod noises;
#[cfg(test)]
mod tests;
mod transfers;
mod values;

/// 作ったエフェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// 一色で限りなく塗る。赤、緑、青、透け。
    Flood([Real; 4]),
    /// 入力の無い、種から決まるノイズ。
    Noise(Turbulence),
    /// 入力の画素の色を行列で変える。
    ColorMatrix {
        /// 行列。
        matrix: Recolor,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 二つの入力を重ねる。
    Composite {
        /// 重ね方。
        mode: Composite,
        /// 下の入力と上の入力のポインタ。無ければ 0。
        inputs: [u32; 2],
    },
    /// 入力を長方形で切り抜く。
    Crop {
        /// 残す範囲の左、上、右、下 (1/4 画素)。
        area: [i32; 4],
        /// 縁を固くする。
        hard: bool,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力を 2D アフィン変換で移す。
    Affine {
        /// 変換。
        warp: Warp,
        /// 最も近い画素で引く。
        nearest: bool,
        /// 縁を固くする。
        hard: bool,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力を点を中心に拡大縮小する。
    Scale {
        /// 倍率と中心。
        scaling: Scaling,
        /// 最も近い画素で引く。
        nearest: bool,
        /// 縁を固くする。
        hard: bool,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力の長方形を原点へ切り出す。
    Atlas {
        /// 切り出す左、上、右、下の画素。
        area: [i32; 4],
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 二つの入力の画素を係数で足し合わせる。
    Arithmetic {
        /// 積、入力 0、入力 1、定数の係数。
        coefficients: [Real; 4],
        /// 二つの入力のポインタ。無ければ 0。
        inputs: [u32; 2],
    },
    /// 入力の画素ごとに色を変える。
    Tone {
        /// 変え方。
        tone: Tone,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力の色と透けを関数で移す。
    Transfer {
        /// 関数。
        transfer: Transfer,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力を限りなく広げる。
    Spread {
        /// 広げ方。
        spread: Spread,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 入力の周りの画素を見る。
    Neighbor {
        /// 見方。
        neighborhood: Neighborhood,
        /// 入力のビットマップのポインタ。無ければ 0。
        input: u32,
    },
    /// 二つの入力の画素を混ぜる。
    Blend {
        /// 混ぜ方。
        mode: Blend,
        /// 下の入力と上の入力のポインタ。無ければ 0。
        inputs: [u32; 2],
    },
}

impl Effect {
    /// 入力のポインタ。無い入力は 0。
    ///
    /// # 契約
    /// - 後: Flood とノイズは両方 0、入力が一つのエフェクトは二つ目が 0 @test(sake_d2d1_core::effects::tests::only_bound_effects_hold_inputs)
    #[must_use]
    pub const fn inputs(&self) -> (u32, u32) {
        match self {
            Effect::Flood(_) | Effect::Noise(_) => (0, 0),
            Effect::ColorMatrix { input, .. } | Effect::Crop { input, .. } | Effect::Affine { input, .. } | Effect::Scale { input, .. } | Effect::Atlas { input, .. } | Effect::Tone { input, .. } | Effect::Transfer { input, .. } | Effect::Spread { input, .. } | Effect::Neighbor { input, .. } => (*input, 0),
            Effect::Composite { inputs: [first, second], .. } | Effect::Arithmetic { inputs: [first, second], .. } | Effect::Blend { inputs: [first, second], .. } => (*first, *second),
        }
    }

    /// 入力 `index` の欄。
    ///
    /// # 契約
    /// - 後: Composite、算術合成、Blend は 0 と 1、他の入力のあるエフェクトは 0、Flood とノイズは無し @test(sake_d2d1_core::effects::tests::each_effect_has_its_own_inputs)
    pub const fn slot(&mut self, index: u32) -> Option<&mut u32> {
        match (self, index) {
            (Effect::ColorMatrix { input, .. } | Effect::Crop { input, .. } | Effect::Affine { input, .. } | Effect::Scale { input, .. } | Effect::Atlas { input, .. } | Effect::Tone { input, .. } | Effect::Transfer { input, .. } | Effect::Spread { input, .. } | Effect::Neighbor { input, .. }, 0) => Some(input),
            (Effect::Composite { inputs: [first, _], .. } | Effect::Arithmetic { inputs: [first, _], .. } | Effect::Blend { inputs: [first, _], .. }, 0) => Some(first),
            (Effect::Composite { inputs: [_, second], .. } | Effect::Arithmetic { inputs: [_, second], .. } | Effect::Blend { inputs: [_, second], .. }, 1) => Some(second),
            (Effect::Flood(_) | Effect::Noise(_) | Effect::ColorMatrix { .. } | Effect::Crop { .. } | Effect::Composite { .. } | Effect::Affine { .. } | Effect::Scale { .. } | Effect::Atlas { .. } | Effect::Arithmetic { .. } | Effect::Tone { .. } | Effect::Transfer { .. } | Effect::Spread { .. } | Effect::Neighbor { .. } | Effect::Blend { .. }, _) => None,
        }
    }
}

/// エフェクトを番地で引く。
pub trait Effects {
    /// 番地 `at` の物のエフェクト (どの面のポインタでも)。
    fn effect(&mut self, at: u32) -> Option<&mut Effect>;
    /// 番地 `at` が Flood の出力の画像のポインタか。
    fn flooded(&mut self, at: u32) -> bool;
}

pub use inputs::{get_input, get_input_count, set_input_count};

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
/// - 拒む: エフェクトでないか、型の指定か、そのエフェクトに無いか測っていない値
/// - 後: 値を覚えて S_OK @test(sake_d2d1_core::effects::tests::values_are_checked_and_kept) @test(sake::guests d2daffine::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読めないメモリ。
pub fn set_value(mut tuning: Tuning<'_>, (this, index, kind, data, size): (ComObject, Index, EnumNumber, Va, Capacity)) -> Result<Answer, Halt> {
    given(&[data])?;
    let held = *tuning.effects.effect(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    if kind.0 != 0 {
        return Err(refused(D2d1Case::UnmeasuredEffect));
    }
    let made = values::changed(&mut tuning.guest, held, index.0, (data, size))?;
    *tuning.effects.effect(this.0).ok_or_else(|| refused(D2d1Case::NotObject))? = made;
    Ok(Answer::new(0))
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
