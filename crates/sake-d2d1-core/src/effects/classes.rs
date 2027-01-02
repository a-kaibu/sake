//! CLSID とエフェクトの作ったときの値。

use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;
use sake_vector::effect::blends::Blend;
use sake_vector::effect::neighborhood::{Convolve, Neighborhood};
use sake_vector::effect::noise::Turbulence;
use sake_vector::effect::shapes::{Scaling, Warp};
use sake_vector::effect::spread::Spread;
use sake_vector::picture::Extend;
use sake_vector::effect::tones::Tone;
use sake_vector::effect::transfer::{Curve, Line, Steps, Transfer};
use sake_vector::real::Real;

use super::Effect;

/// CLSID_D2D1Flood。
pub(super) const FLOOD: u128 = 0xF238_F68D_0750_CF94_4D8E_AE69_61C2_3C20;
/// CLSID_D2D1ColorMatrix。
pub(super) const COLOR_MATRIX: u128 = 0x11AE_5361_BBB4_2D85_47DF_641C_921F_03D6;

/// CLSID_D2D1Composite。
pub(super) const COMPOSITE: u128 = 0x6DF7_46AC_283B_588B_48F1_F6AC_48FC_9F51;
/// CLSID_D2D1Crop。
pub(super) const CROP: u128 = 0x5BF3_460C_2C6A_47AF_4324_0E9A_E23F_7110;

/// CLSID_D2D12DAffineTransform。
pub(super) const AFFINE: u128 = 0x6CC9_624F_A7E4_8C90_4CFC_6354_6AA9_7485;

/// CLSID_D2D1ArithmeticComposite。
pub(super) const ARITHMETIC: u128 = 0x8709_F2DA_C4F1_4AA2_4784_049A_FC15_1437;
/// CLSID_D2D1Saturation。
pub(super) const SATURATION: u128 = 0xF76B_08B2_C040_CEA0_459F_327D_5CB2_D9CF;
/// CLSID_D2D1Opacity。
pub(super) const OPACITY: u128 = 0x4CBD_F885_46C6_9480_4454_DE28_811D_79A4;
/// CLSID_D2D1Invert。
pub(super) const INVERT: u128 = 0x6302_81F0_726B_FDB6_4E84_CB39_E0C3_784D;
/// CLSID_D2D1Grayscale。
pub(super) const GRAYSCALE: u128 = 0x44E6_AE20_FB52_6D83_42E0_3725_36DD_E0EB;
/// CLSID_D2D1HueRotation。
pub(super) const HUE: u128 = 0xB63E_4DF4_73BD_859E_491B_4B32_0F44_58EC;
/// CLSID_D2D1Blend。
pub(super) const BLEND: u128 = 0x5DC6_7A54_90C8_20AD_4CDD_13F8_81C5_B77B;
/// CLSID_D2D1LinearTransfer。
pub(super) const LINEAR: u128 = 0x066C_039C_9767_519B_4ACC_63EF_AD47_C8FD;
/// CLSID_D2D1GammaTransfer。
pub(super) const GAMMA: u128 = 0x428E_A1C0_D08C_C1B0_41A0_C419_4094_44C4;
/// CLSID_D2D1DiscreteTransfer。
pub(super) const DISCRETE: u128 = 0x6CC3_661B_04E5_06AF_454B_488E_9086_6FCD;
/// CLSID_D2D1Premultiply。
pub(super) const PREMULTIPLY: u128 = 0xB2DE_1A47_1D3E_D280_4018_DEED_06EA_B419;
/// CLSID_D2D1UnPremultiply。
pub(super) const UNPREMULTIPLY: u128 = 0xF710_D147_63BB_9999_41ED_AD8D_FB9A_C489;
/// CLSID_D2D1Tile。
pub(super) const TILE: u128 = 0x9F65_02AD_A20F_3BB1_4BC5_3B76_B078_4138;
/// CLSID_D2D1Border。
pub(super) const BORDER: u128 = 0x274D_8727_4A7C_6A8C_43C7_4ACF_2A2D_49C0;
/// CLSID_D2D1Morphology。
pub(super) const MORPHOLOGY: u128 = 0x02E2_AB01_1039_CBBF_4C2D_626A_EAE6_C40D;
/// CLSID_D2D1ConvolveMatrix。
pub(super) const CONVOLVE: u128 = 0x3E84_7738_CC23_41A3_4331_5533_407F_8C08;

/// CLSID_D2D1Scale。
pub(super) const SCALE: u128 = 0xD7A5_3479_600C_4EA4_4D0E_3846_9DAF_9369;
/// CLSID_D2D1Atlas。
pub(super) const ATLAS: u128 = 0x08F4_4FF1_5424_F0A5_4FE2_FDCF_913E_2BE4;

/// CLSID_D2D1Turbulence。
pub(super) const TURBULENCE: u128 = 0xC99F_2C73_FDA2_29BA_4AD7_889A_CF2B_B6AE;

impl Effect {
    /// CLSID のエフェクトの、作ったときの値。測っていない CLSID は `None`。
    ///
    /// # 契約
    /// - 後: Flood は不透明な黒、ColorMatrix は色を変えない行列、Composite は SOURCE_OVER、Crop は切り抜かない、アフィン変換は変えない。縁は透けた黒へ移り、引き方は線形。算術合成は積だけ、彩度は 0.5、透明度は 1、色相の回転は 0 度、Blend は乗算、変換の関数は値を変えず、変換表は {0, 1}、並べる長方形は (0, 0, 100, 100)、縁は端の画素、膨張と収縮は 1x1 の収縮、畳み込みは画を変えない。拡大縮小は 1 倍、切り出しは全体、ノイズは大きさの指定なし。入力は無し @test(sake_d2d1_core::effects::tests::effects_start_with_their_defaults) @test(sake::guests d2dcompose::the_default_host_matches_windows)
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
            TILE => Some(Effect::Spread { spread: Spread::Tile([0, 0, 100, 100]), input: 0 }),
            BORDER => Some(Effect::Spread { spread: Spread::Border([Extend::Clamp; 2]), input: 0 }),
            MORPHOLOGY => Some(Effect::Neighbor { neighborhood: Neighborhood::Morphology { dilate: false, size: [1, 1] }, input: 0 }),
            CONVOLVE => Some(Effect::Neighbor { neighborhood: Neighborhood::Convolve(Convolve::IDENTITY), input: 0 }),
            SCALE => Some(Effect::Scale { scaling: Scaling::IDENTITY, nearest: false, hard: false, input: 0 }),
            ATLAS => Some(Effect::Atlas { area: [0, 0, i32::MAX, i32::MAX], input: 0 }),
            TURBULENCE => Some(Effect::Noise(Turbulence::DEFAULT)),
            _ => None,
        }
    }
}
