//! エフェクト (ID2D1Effect)。出力の画像はエフェクトと同じ参照の数を持つ別のポインタ。
//!
//! Flood、ColorMatrix、Composite、Crop、2D アフィン変換、算術合成、色を変えるエフェクト (彩度、透明度、反転、灰色、色相の回転)、
//! Blend、透けの掛け外し、変換の関数
//! (guest/d2deffect.golden、d2dcompose.golden、d2daffine.golden、d2dfilter.golden、d2dtone.golden、d2dtransfer.golden)。

use sake_save::Save;
use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;
use sake_vector::effect::blends::Blend;
use sake_vector::effect::shapes::Warp;
use sake_vector::effect::tones::Tone;
use sake_vector::effect::transfer::{Curve, Line, Steps, Transfer};
use sake_vector::real::Real;
use sake_winapi::args::{Capacity, ComObject, EnumNumber, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, refused};
use crate::interfaces::{Class, Face};
use crate::unknown::{Faces, Showing};

#[cfg(test)]
mod tests;
mod transfers;
mod values;

/// CLSID_D2D1Flood。
const FLOOD: u128 = 0xF238_F68D_0750_CF94_4D8E_AE69_61C2_3C20;
/// CLSID_D2D1ColorMatrix。
const COLOR_MATRIX: u128 = 0x11AE_5361_BBB4_2D85_47DF_641C_921F_03D6;

/// CLSID_D2D1Composite。
const COMPOSITE: u128 = 0x6DF7_46AC_283B_588B_48F1_F6AC_48FC_9F51;
/// CLSID_D2D1Crop。
const CROP: u128 = 0x5BF3_460C_2C6A_47AF_4324_0E9A_E23F_7110;

/// CLSID_D2D12DAffineTransform。
const AFFINE: u128 = 0x6CC9_624F_A7E4_8C90_4CFC_6354_6AA9_7485;

/// CLSID_D2D1ArithmeticComposite。
const ARITHMETIC: u128 = 0x8709_F2DA_C4F1_4AA2_4784_049A_FC15_1437;
/// CLSID_D2D1Saturation。
const SATURATION: u128 = 0xF76B_08B2_C040_CEA0_459F_327D_5CB2_D9CF;
/// CLSID_D2D1Opacity。
const OPACITY: u128 = 0x4CBD_F885_46C6_9480_4454_DE28_811D_79A4;
/// CLSID_D2D1Invert。
const INVERT: u128 = 0x6302_81F0_726B_FDB6_4E84_CB39_E0C3_784D;
/// CLSID_D2D1Grayscale。
const GRAYSCALE: u128 = 0x44E6_AE20_FB52_6D83_42E0_3725_36DD_E0EB;
/// CLSID_D2D1HueRotation。
const HUE: u128 = 0xB63E_4DF4_73BD_859E_491B_4B32_0F44_58EC;
/// CLSID_D2D1Blend。
const BLEND: u128 = 0x5DC6_7A54_90C8_20AD_4CDD_13F8_81C5_B77B;
/// CLSID_D2D1LinearTransfer。
const LINEAR: u128 = 0x066C_039C_9767_519B_4ACC_63EF_AD47_C8FD;
/// CLSID_D2D1GammaTransfer。
const GAMMA: u128 = 0x428E_A1C0_D08C_C1B0_41A0_C419_4094_44C4;
/// CLSID_D2D1DiscreteTransfer。
const DISCRETE: u128 = 0x6CC3_661B_04E5_06AF_454B_488E_9086_6FCD;
/// CLSID_D2D1Premultiply。
const PREMULTIPLY: u128 = 0xB2DE_1A47_1D3E_D280_4018_DEED_06EA_B419;
/// CLSID_D2D1UnPremultiply。
const UNPREMULTIPLY: u128 = 0xF710_D147_63BB_9999_41ED_AD8D_FB9A_C489;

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
    /// 二つの入力の画素を混ぜる。
    Blend {
        /// 混ぜ方。
        mode: Blend,
        /// 下の入力と上の入力のポインタ。無ければ 0。
        inputs: [u32; 2],
    },
}

impl Effect {
    /// CLSID のエフェクトの、作ったときの値。測っていない CLSID は `None`。
    ///
    /// # 契約
    /// - 後: Flood は不透明な黒、ColorMatrix は色を変えない行列、Composite は SOURCE_OVER、Crop は切り抜かない、アフィン変換は変えない。縁は透けた黒へ移り、引き方は線形。算術合成は積だけ、彩度は 0.5、透明度は 1、色相の回転は 0 度、Blend は乗算、変換の関数は値を変えず、変換表は {0, 1}。入力は無し @test(sake_d2d1_core::effects::tests::effects_start_with_their_defaults) @test(sake::guests d2dcompose::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(clsid: [u8; 16]) -> Option<Effect> {
        match u128::from_le_bytes(clsid) {
            FLOOD => Some(Effect::Flood([Real::ZERO, Real::ZERO, Real::ZERO, Real::ONE])),
            COLOR_MATRIX => Some(Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 }),
            COMPOSITE => Some(Effect::Composite { mode: Composite::Over, inputs: [0; 2] }),
            CROP => Some(Effect::Crop { area: [i32::MIN, i32::MIN, i32::MAX, i32::MAX], hard: false, input: 0 }),
            AFFINE => Some(Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: 0 }),
            ARITHMETIC => Some(Effect::Arithmetic { coefficients: [Real::ONE, Real::ZERO, Real::ZERO, Real::ZERO], inputs: [0; 2] }),
            SATURATION => Some(Effect::Tone { tone: Tone::Saturation(Real::HALF), input: 0 }),
            OPACITY => Some(Effect::Tone { tone: Tone::Opacity(Real::ONE), input: 0 }),
            INVERT => Some(Effect::Tone { tone: Tone::Invert, input: 0 }),
            GRAYSCALE => Some(Effect::Tone { tone: Tone::Grayscale, input: 0 }),
            HUE => Some(Effect::Tone { tone: Tone::Hue(Real::ZERO), input: 0 }),
            BLEND => Some(Effect::Blend { mode: Blend::MULTIPLY, inputs: [0; 2] }),
            LINEAR => Some(Effect::Transfer { transfer: Transfer::Linear([Line::IDENTITY; 4]), input: 0 }),
            GAMMA => Some(Effect::Transfer { transfer: Transfer::Gamma([Curve::IDENTITY; 4]), input: 0 }),
            DISCRETE => Some(Effect::Transfer { transfer: Transfer::Discrete([Steps::DEFAULT; 4]), input: 0 }),
            PREMULTIPLY => Some(Effect::Tone { tone: Tone::Premultiply, input: 0 }),
            UNPREMULTIPLY => Some(Effect::Tone { tone: Tone::Unpremultiply, input: 0 }),
            _ => None,
        }
    }

    /// 入力のポインタ。無い入力は 0。
    ///
    /// # 契約
    /// - 後: Flood は両方 0、入力が一つのエフェクトは二つ目が 0 @test(sake_d2d1_core::effects::tests::only_bound_effects_hold_inputs)
    #[must_use]
    pub const fn inputs(&self) -> (u32, u32) {
        match self {
            Effect::Flood(_) => (0, 0),
            Effect::ColorMatrix { input, .. } | Effect::Crop { input, .. } | Effect::Affine { input, .. } | Effect::Tone { input, .. } | Effect::Transfer { input, .. } => (*input, 0),
            Effect::Composite { inputs: [first, second], .. } | Effect::Arithmetic { inputs: [first, second], .. } | Effect::Blend { inputs: [first, second], .. } => (*first, *second),
        }
    }

    /// 入力 `index` の欄。
    ///
    /// # 契約
    /// - 後: Composite、算術合成、Blend は 0 と 1、他の入力のあるエフェクトは 0、Flood は無し @test(sake_d2d1_core::effects::tests::each_effect_has_its_own_inputs)
    pub const fn slot(&mut self, index: u32) -> Option<&mut u32> {
        match (self, index) {
            (Effect::ColorMatrix { input, .. } | Effect::Crop { input, .. } | Effect::Affine { input, .. } | Effect::Tone { input, .. } | Effect::Transfer { input, .. }, 0) => Some(input),
            (Effect::Composite { inputs: [first, _], .. } | Effect::Arithmetic { inputs: [first, _], .. } | Effect::Blend { inputs: [first, _], .. }, 0) => Some(first),
            (Effect::Composite { inputs: [_, second], .. } | Effect::Arithmetic { inputs: [_, second], .. } | Effect::Blend { inputs: [_, second], .. }, 1) => Some(second),
            (Effect::Flood(_) | Effect::ColorMatrix { .. } | Effect::Crop { .. } | Effect::Composite { .. } | Effect::Affine { .. } | Effect::Arithmetic { .. } | Effect::Tone { .. } | Effect::Transfer { .. } | Effect::Blend { .. }, _) => None,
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
