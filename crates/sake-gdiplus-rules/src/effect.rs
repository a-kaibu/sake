//! 画像の効果。作れる効果はぼかしだけで、答えと画素は guest/gdipfx.golden。

use sake_save::Save;

pub mod blur;

/// ぼかしの効果の GUID (`BlurEffectGuid`)。
const BLUR: u128 = 0xd4fd_c534_28be_f29e_482b_1843_633c_80a4;
/// ぼかしでない効果の GUID。並びはバイトの順。
const OTHERS: [u128; 10] = [
    0x4251_bf40_c562_718f_402c_c526_63cb_f3ee,
    0x74dd_14fe_685f_11a5_40e3_7933_718f_2615,
    0x1232_5c2d_c0d0_ccb3_40d7_0f7f_a7ce_72a9,
    0x3d34_1cad_97ea_4c9f_4c17_8ec4_d3a1_dbe1,
    0x5f9c_6ae2_0871_f0a5_4d87_eb07_8b2d_d6c3,
    0x253a_b303_a817_348c_4f3a_2a31_99c3_54ec,
    0x2c7a_2d4c_ad44_8994_4441_2848_1077_af00,
    0xf870_6b49_ca29_6496_48da_251e_537e_597d,
    0x32b6_3628_c53c_4995_4266_69a4_74d2_9d05,
    0x3da5_81b8_8ed4_9b9d_4a67_58e4_dd6a_0022,
];

/// `GdipCreateEffect` に渡された GUID の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// ぼかし。
    Blur,
    /// GDI+ にある、ぼかしでない効果。
    Other,
    /// GDI+ に無い GUID。
    Unknown,
}

/// GUID のバイト `guid` の効果。
///
/// # 契約
/// - 後: ぼかしの GUID は [`Named::Blur`]、他の 10 の効果は [`Named::Other`]、残りは [`Named::Unknown`] @test(sake_gdiplus_rules::effect::tests::guids_name_their_effects)
#[must_use]
pub fn named(guid: [u8; 16]) -> Named {
    let guid = u128::from_le_bytes(guid);
    if guid == BLUR {
        Named::Blur
    } else if OTHERS.contains(&guid) {
        Named::Other
    } else {
        Named::Unknown
    }
}

/// ぼかしの引数 (`BlurParams`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blur {
    /// 半径の単精度のビット列。
    pub radius: u32,
    /// 端を透明に広げるか (0 でなければ広げる)。
    pub expand: u32,
}

impl Default for Blur {
    /// 作ったばかりの効果の引数: 半径 10、広げない。
    fn default() -> Blur {
        Blur { radius: 10.0_f32.to_bits(), expand: 0 }
    }
}

/// `GdipSetEffectParameters` が受ける半径の最大。
const MOST_RADIUS: f32 = 256.0;

impl Blur {
    /// 引数の二語 `radius`・`expand` の指定。
    ///
    /// # 契約
    /// - 拒む: 半径が 0 未満か 256 を超えるか非数なら `None` @test(sake_gdiplus_rules::effect::tests::a_radius_outside_the_range_is_refused)
    /// - 後: 語のままの引数 @test(sake_gdiplus_rules::effect::tests::a_radius_outside_the_range_is_refused)
    #[must_use]
    pub fn of([radius, expand]: [u32; 2]) -> Option<Blur> {
        (0.0..=MOST_RADIUS).contains(&f32::from_bits(radius)).then_some(Blur { radius, expand })
    }

    /// 引数の二語。
    #[must_use]
    pub const fn words(self) -> [u32; 2] {
        [self.radius, self.expand]
    }
}

#[cfg(test)]
mod tests;
