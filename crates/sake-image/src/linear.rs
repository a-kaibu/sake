//! sRGB の値と線形の光の間の変換。
//!
//! Windows (WindowsCodecs の MIL) は、8 ビットの値ごとの線形の値 (節) を 255 倍して単精度で持ち、間を線形に補間する。戻りは、
//! 8 ビットへは 3354 等分の表を引き、16 ビットへは節の間を 256 等分する。丸めの順と精度は Windows の答えで決めた
//! (docs/measured/windowscodecs.md)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::place::index;

/// 8 ビットの sRGB の値ごとの線形の値の 255 倍 (単精度のビット)。最後は終わりの節 255。
///
/// 倍精度で求めて一度だけ単精度へ丸めた値で、15 番だけ一つ大きい (Windows の表がそうなっている)。
const KNOTS: [u32; 257] = [
    0x0000_0000, 0x3d9e_8391, 0x3e1e_8391, 0x3e6d_c55a, 0x3e9e_8391, 0x3ec6_2475, 0x3eed_c55a, 0x3f0a_b31f, 0x3f1e_8391, 0x3f32_5403, 0x3f46_2475,
    0x3f5a_763c, 0x3f70_009d, 0x3f83_5de4, 0x3f8f_5630, 0x3f9b_eb76, 0x3fa9_1fed, 0x3fb6_f5c1, 0x3fc5_6f15, 0x3fd4_8dfd, 0x3fe4_5487, 0x3ff4_c4b6,
    0x4002_f042, 0x400b_d4f2, 0x4015_115e, 0x401e_a678, 0x4028_952d, 0x4032_de65, 0x403d_8308, 0x4048_83f7, 0x4053_e212, 0x405f_9e35, 0x406b_b939,
    0x4078_33f5, 0x4082_879e, 0x4089_25f0, 0x408f_f556, 0x4096_f638, 0x409e_28fa, 0x40a5_8dff, 0x40ad_25aa, 0x40b4_f05c, 0x40bc_ee75, 0x40c5_2054,
    0x40cd_8658, 0x40d6_20dd, 0x40de_f040, 0x40e7_f4dc, 0x40f1_2f0b, 0x40fa_9f28, 0x4102_22c5, 0x4107_1144, 0x410c_1b3e, 0x4111_40dd, 0x4116_824b,
    0x411b_dfb4, 0x4121_5940, 0x4126_ef1b, 0x412c_a16c, 0x4132_705d, 0x4138_5c16, 0x413e_64c0, 0x4144_8a82, 0x414a_cd84, 0x4151_2ded, 0x4157_abe3,
    0x415e_478f, 0x4165_0116, 0x416b_d89e, 0x4172_ce4c, 0x4179_e247, 0x4180_8a5a, 0x4184_32dc, 0x4187_eabb, 0x418b_b20a, 0x418f_88db, 0x4193_6f40,
    0x4197_654b, 0x419b_6b0e, 0x419f_8099, 0x41a3_a600, 0x41a7_db52, 0x41ac_20a2, 0x41b0_7600, 0x41b4_db7e, 0x41b9_512d, 0x41bd_d71d, 0x41c2_6d5f,
    0x41c7_1404, 0x41cb_cb1d, 0x41d0_92b9, 0x41d5_6aea, 0x41da_53bf, 0x41df_4d49, 0x41e4_5797, 0x41e9_72bb, 0x41ee_9ec3, 0x41f3_dbc0, 0x41f9_29c1,
    0x41fe_88d6, 0x4201_fc87, 0x4204_bd3d, 0x4207_8693, 0x420a_5893, 0x420d_3343, 0x4210_16ac, 0x4213_02d4, 0x4215_f7c3, 0x4218_f580, 0x421b_fc14,
    0x421f_0b85, 0x4222_23da, 0x4225_451c, 0x4228_6f52, 0x422b_a281, 0x422e_deb3, 0x4232_23ee, 0x4235_7239, 0x4238_c99c, 0x423c_2a1c, 0x423f_93c3,
    0x4243_0695, 0x4246_829c, 0x424a_07dc, 0x424d_965e, 0x4251_2e29, 0x4254_cf42, 0x4258_79b2, 0x425c_2d7e, 0x425f_eaae, 0x4263_b149, 0x4267_8154,
    0x426b_5ad7, 0x426f_3dd9, 0x4273_2a60, 0x4277_2072, 0x427b_2017, 0x427f_2955, 0x4281_9e19, 0x4283_ac5a, 0x4285_bf72, 0x4287_d763, 0x4289_f431,
    0x428c_15df, 0x428e_3c6f, 0x4290_67e6, 0x4292_9847, 0x4294_cd93, 0x4297_07d0, 0x4299_46ff, 0x429b_8b25, 0x429d_d443, 0x42a0_225e, 0x42a2_7578,
    0x42a4_cd94, 0x42a7_2ab5, 0x42a9_8cdf, 0x42ab_f415, 0x42ae_6059, 0x42b0_d1ae, 0x42b3_4819, 0x42b5_c39a, 0x42b8_4437, 0x42ba_c9f0, 0x42bd_54cb,
    0x42bf_e4c8, 0x42c2_79ed, 0x42c5_143a, 0x42c7_b3b4, 0x42ca_585d, 0x42cd_0238, 0x42cf_b148, 0x42d2_6590, 0x42d5_1f13, 0x42d7_ddd4, 0x42da_a1d5,
    0x42dd_6b19, 0x42e0_39a4, 0x42e3_0d78, 0x42e5_e698, 0x42e8_c506, 0x42eb_a8c6, 0x42ee_91da, 0x42f1_8046, 0x42f4_740b, 0x42f7_6d2d, 0x42fa_6baf,
    0x42fd_6f92, 0x4300_3c6e, 0x4301_c3c6, 0x4303_4dd3, 0x4304_da97, 0x4306_6a13, 0x4307_fc49, 0x4309_9139, 0x430b_28e5, 0x430c_c34e, 0x430e_6076,
    0x4310_005e, 0x4311_a307, 0x4313_4873, 0x4314_f0a4, 0x4316_9b99, 0x4318_4955, 0x4319_f9d9, 0x431b_ad27, 0x431d_633f, 0x431f_1c22, 0x4320_d7d3,
    0x4322_9653, 0x4324_57a2, 0x4326_1bc3, 0x4327_e2b5, 0x4329_ac7c, 0x432b_7917, 0x432d_4888, 0x432f_1ad1, 0x4330_eff3, 0x4332_c7ee, 0x4334_a2c5,
    0x4336_8079, 0x4338_610a, 0x433a_447a, 0x433c_2acb, 0x433e_13fd, 0x4340_0011, 0x4341_ef0a, 0x4343_e0e8, 0x4345_d5ad, 0x4347_cd59, 0x4349_c7ee,
    0x434b_c56d, 0x434d_c5d8, 0x434f_c92f, 0x4351_cf74, 0x4353_d8a8, 0x4355_e4cd, 0x4357_f3e2, 0x435a_05eb, 0x435c_1ae7, 0x435e_32d8, 0x4360_4dc0,
    0x4362_6b9f, 0x4364_8c77, 0x4366_b048, 0x4368_d714, 0x436b_00dd, 0x436d_2da3, 0x436f_5d68, 0x4371_902c, 0x4373_c5f1, 0x4375_feb8, 0x4378_3a82,
    0x437a_7951, 0x437c_bb25, 0x437f_0000, 0x437f_0000,
];

/// 線形の値の 3354 倍を整数に丸めた番目 (0..=3354) から 8 ビットの値への表の、値 1..=255 の始まる番目。
const STEPS: [u16; 255] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17, 19, 20, 22, 23, 25, 27, 28, 30, 32, 34, 36, 38, 41, 43, 45, 48, 50, 53, 56, 58, 61, 64,
    67, 70, 73, 77, 80, 83, 87, 90, 94, 98, 102, 105, 109, 114, 118, 122, 126, 131, 135, 140, 145, 150, 155, 160, 165, 170, 175, 180, 186, 192,
    197, 203, 209, 215, 221, 227, 233, 240, 246, 253, 259, 266, 273, 280, 287, 294, 302, 309, 316, 324, 332, 339, 347, 355, 364, 372, 380, 389,
    397, 406, 415, 423, 432, 442, 451, 460, 470, 479, 489, 499, 508, 518, 529, 539, 549, 560, 570, 581, 592, 603, 614, 625, 636, 648, 659, 671,
    682, 694, 706, 718, 731, 743, 755, 768, 781, 794, 807, 820, 833, 846, 860, 873, 887, 901, 915, 929, 943, 957, 972, 986, 1001, 1016, 1031,
    1046, 1061, 1077, 1092, 1108, 1123, 1139, 1155, 1171, 1188, 1204, 1221, 1237, 1254, 1271, 1288, 1305, 1323, 1340, 1358, 1375, 1393, 1411,
    1429, 1447, 1466, 1484, 1503, 1522, 1541, 1560, 1579, 1598, 1618, 1638, 1657, 1677, 1697, 1717, 1738, 1758, 1779, 1799, 1820, 1841, 1863,
    1884, 1905, 1927, 1949, 1970, 1992, 2015, 2037, 2059, 2082, 2105, 2128, 2151, 2174, 2197, 2220, 2244, 2268, 2292, 2316, 2340, 2364, 2389,
    2413, 2438, 2463, 2488, 2513, 2539, 2564, 2590, 2616, 2641, 2668, 2694, 2720, 2747, 2773, 2800, 2827, 2855, 2882, 2909, 2937, 2965, 2993,
    3021, 3049, 3077, 3106, 3134, 3163, 3192, 3221, 3251, 3280, 3310, 3340,
];

/// 1/255 に最も近い倍精度。
const PART: f64 = f64::from_bits(0x3f70_1010_1010_1010);

/// 節の値 (線形の値の 255 倍)。
///
/// # 契約
/// - 後: 番目の節。表の外は終わりの節 255 @test(bytes_and_words_match_the_measured_grays)
///
/// 篩型で絞らない: 番目はどの値でも (表の外は終わりの節)
#[flux_rs::spec(fn(usize) -> f32)]
fn knot(at: usize) -> f32 {
    f32::from_bits(KNOTS.get(at).copied().unwrap_or(0x437f_0000))
}

/// 倍精度の値を最も近い単精度へ丸める (中央は偶数)。
///
/// # 契約
/// - 前: 0 か、2^-126 以上 2^127 未満
/// - 後: `value` に最も近い単精度 @kani(narrowing_rounds_to_even)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(f64) -> f32)]
pub(crate) const fn narrow(value: f64) -> f32 {
    let bits = value.to_bits();
    if bits == 0 {
        return 0.0;
    }
    // 仮数の下の 29 ビットを落とし、落とした分が半分を超えるか、ちょうど半分で残りが奇数なら上げる。指数の下駄を 1023 から 127 へ。
    let (kept, dropped) = (bits >> 29, bits & 0x1fff_ffff);
    let up = dropped > 0x1000_0000 || (dropped == 0x1000_0000 && kept & 1 == 1);
    let rounded = if up { kept.wrapping_add(1) } else { kept };
    let [b0, b1, b2, b3, ..] = rounded.wrapping_sub(0x1_c000_0000).to_le_bytes();
    f32::from_bits(u32::from_le_bytes([b0, b1, b2, b3]))
}

/// 0 以上 2^32 未満の値の整数の部分。
///
/// # 契約
/// - 前: 0 以上 2^32 未満
/// - 後: `value` を超えない最大の整数 @kani(whole_parts_are_floors)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(f64) -> u32)]
pub(crate) fn whole(value: f64) -> u32 {
    // 2^52 を足すと、整数が仮数の下のビットに現れる。
    let [b0, b1, b2, b3, ..] = (value.floor() + 4_503_599_627_370_496.0).to_bits().to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 線形の三色の明るさ (Rec. 709 の重み、単精度でこの順に足す)。
///
/// # 契約
/// - 後: r * 0.2126 + g * 0.7152 + b * 0.0722 @test(bytes_and_words_match_the_measured_grays)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(f32, f32, f32) -> f32)]
fn luma(r: f32, g: f32, b: f32) -> f32 {
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

/// 16 ビットの sRGB の値の線形の値: 節の間の位置 (値の 65281/256 倍、下 16 ビットが端数) を倍精度で補間する。
///
/// # 契約
/// - 後: 0 から 1 の、Windows と同じ単精度 @test(bytes_and_words_match_the_measured_grays)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u16) -> f32)]
fn light_of_word(value: u16) -> f32 {
    let place = u32::from(value).wrapping_mul(0xff01) >> 8;
    let [low, high, at, _] = place.to_le_bytes();
    let (from, to) = (f64::from(knot(usize::from(at))), f64::from(knot(usize::from(at).wrapping_add(1))));
    let part = f64::from(u16::from_le_bytes([low, high])) * (1.0 / 65_536.0);
    narrow((from + (to - from) * part) * PART)
}

/// 線形の値の 16 ビットの sRGB の値: 255 倍した値を節の間に置き、節の間の 256 等分の番目に丸め、その 8.8 の位置を 16 ビットに広げる。
///
/// # 契約
/// - 後: 0 以下は 0、1 以上は 65535。間は 0 のほか 256 の倍数にならない値 @test(bytes_and_words_match_the_measured_grays)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(f32) -> u16)]
fn word_of_light(value: f32) -> u16 {
    let scaled = f64::from(value) * 255.0;
    if scaled <= 0.0 {
        return 0;
    }
    if scaled >= 255.0 {
        return u16::MAX;
    }
    let after = KNOTS.partition_point(|&knot| f64::from(f32::from_bits(knot)) <= scaled);
    let at = after.wrapping_sub(1);
    let (from, to) = (knot(at), knot(after));
    let part = whole((scaled - f64::from(from)) / f64::from(to - from) * 256.0 + 0.5);
    // 節は 256 個までなので、番号は一つのバイトに収まる。
    let [knot_at, ..] = at.to_le_bytes();
    let place = u32::from(knot_at).wrapping_mul(256).wrapping_add(part);
    let [_, _, low, high] = place.wrapping_mul(0x1_0101).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 三色 (赤・緑・青) の 16 ビットの値の、16 ビットの灰色。
///
/// # 契約
/// - 後: 三色の線形の値の明るさを 16 ビットへ戻した値 @test(bytes_and_words_match_the_measured_grays)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u16, u16, u16) -> u16)]
pub(crate) fn gray_word(r: u16, g: u16, b: u16) -> u16 {
    word_of_light(luma(light_of_word(r), light_of_word(g), light_of_word(b)))
}

/// 16 ビットの灰色を、色の形式の 16 ビットの値にする: 線形の値を通るので、1 だけ動く値がある。
///
/// # 契約
/// - 後: 線形の値にして 16 ビットへ戻した値 @test(gray_words_pass_through_light)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u16) -> u16)]
pub(crate) fn color_word(gray: u16) -> u16 {
    word_of_light(light_of_word(gray))
}

/// 8 ビットの灰色を作る表。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Curve {
    /// 8 ビットの値ごとの線形の値。
    lights: [f32; 256],
    /// 線形の値の 3354 倍を丸めた番目ごとの 8 ビットの値。
    bytes: Vec<u8>,
}

impl Curve {
    /// 表を作る。
    ///
    /// # 契約
    /// - 後: Windows の節と段から作った表 @test(bytes_and_words_match_the_measured_grays)
    #[flux_rs::spec(fn() -> Self)]
    pub(crate) fn new() -> Curve {
        let mut lights = [0.0; 256];
        for (light, &knot) in lights.iter_mut().zip(&KNOTS) {
            *light = narrow(f64::from(f32::from_bits(knot)) * PART);
        }
        let mut bytes = Vec::with_capacity(3355);
        for (value, &end) in (0_u8..=255).zip(STEPS.iter().chain(&[3355])) {
            bytes.resize(usize::from(end), value);
        }
        Curve { lights, bytes }
    }

    /// 8 ビットの値の線形の値。
    ///
    /// # 契約
    /// - 後: 0 から 1 @test(bytes_and_words_match_the_measured_grays)
    ///
    /// 篩型で絞らない: 全ての値を受ける
    #[flux_rs::spec(fn(&Self, u8) -> f32)]
    fn light(&self, value: u8) -> f32 {
        self.lights.get(usize::from(value)).copied().unwrap_or(0.0)
    }

    /// 線形の値の 8 ビットの sRGB の値: 3354 倍を最も近い整数 (中央は上) に丸めた番目の値。
    ///
    /// # 契約
    /// - 後: 0 以下は 0、1 以上は 255 @test(bytes_and_words_match_the_measured_grays)
    ///
    /// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
    #[flux_rs::spec(fn(&Self, f32) -> u8)]
    fn byte(&self, value: f32) -> u8 {
        if value <= 0.0 {
            return 0;
        }
        if value >= 1.0 {
            return u8::MAX;
        }
        let at = whole(f64::from(value * 3354.0) + 0.5);
        self.bytes.get(index(at)).copied().unwrap_or(u8::MAX)
    }

    /// 三色 (赤・緑・青) の 8 ビットの値の、8 ビットの灰色。
    ///
    /// # 契約
    /// - 後: 三色の線形の値の明るさを 8 ビットへ戻した値。三色が同じならその値 @test(bytes_and_words_match_the_measured_grays)
    ///
    /// 篩型で絞らない: 全ての値を受ける
    #[flux_rs::spec(fn(&Self, u8, u8, u8) -> u8)]
    pub(crate) fn gray(&self, r: u8, g: u8, b: u8) -> u8 {
        self.byte(luma(self.light(r), self.light(g), self.light(b)))
    }

    /// 16 ビットの灰色の、8 ビットの灰色。
    ///
    /// # 契約
    /// - 後: 線形の値の明るさを 8 ビットへ戻した値 @test(gray_words_narrow_at_the_measured_steps)
    ///
    /// 篩型で絞らない: 全ての値を受ける
    #[flux_rs::spec(fn(&Self, u16) -> u8)]
    pub(crate) fn byte_of_word(&self, gray: u16) -> u8 {
        let light = light_of_word(gray);
        self.byte(luma(light, light, light))
    }
}
