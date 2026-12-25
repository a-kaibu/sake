//! 副帯域の合成 (付属書 3-A): 32 個の副帯域の値から 32 個の標本を作る。
//!
//! 仕様の行列 V[i] = Σ cos((16 + i)(2k + 1)π/64) S[k] を、角の対称を使って少ない積で計算する。単精度の丸めの差が標本に
//! 残るので、積の組と足す順は Windows の復号器と同じ (docs/measured/mpeg1.md)。

use std::f32::consts::FRAC_1_SQRT_2;

use super::BANDS;

/// 合成の窓 (付属書 3-B の表 3-B.3) の前半と中央。2^-16 を単位とする整数で、後ろ半分は折り返し。
const WINDOW: [i32; 257] = [
    0, -1, -1, -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -4, -4, -5, -5, -6, -7, -7, -8, -9, -10, -11, -13, -14, -16, -17, -19, -21, -24, -26, -29, -31,
    -35, -38, -41, -45, -49, -53, -58, -63, -68, -73, -79, -85, -91, -97, -104, -111, -117, -125, -132, -139, -147, -154, -161, -169, -176, -183,
    -190, -196, -202, -208, 213, 218, 222, 225, 227, 228, 228, 227, 224, 221, 215, 208, 200, 189, 177, 163, 146, 127, 106, 83, 57, 29, -2, -36, -72,
    -111, -153, -197, -244, -294, -347, -401, -459, -519, -581, -645, -711, -779, -848, -919, -991, -1_064, -1_137, -1_210, -1_283, -1_356, -1_428,
    -1_498, -1_567, -1_634, -1_698, -1_759, -1_817, -1_870, -1_919, -1_962, -2_001, -2_032, -2_057, -2_075, -2_085, -2_087, -2_080, -2_063, 2_037,
    2_000, 1_952, 1_893, 1_822, 1_739, 1_644, 1_535, 1_414, 1_280, 1_131, 970, 794, 605, 402, 185, -45, -288, -545, -814, -1_095, -1_388, -1_692,
    -2_006, -2_330, -2_663, -3_004, -3_351, -3_705, -4_063, -4_425, -4_788, -5_153, -5_517, -5_879, -6_237, -6_589, -6_935, -7_271, -7_597, -7_910,
    -8_209, -8_491, -8_755, -8_998, -9_219, -9_416, -9_585, -9_727, -9_838, -9_916, -9_959, -9_966, -9_935, -9_863, -9_750, -9_592, -9_389, -9_139,
    -8_840, -8_492, -8_092, -7_640, -7_134, 6_574, 5_959, 5_288, 4_561, 3_776, 2_935, 2_037, 1_082, 70, -998, -2_122, -3_300, -4_533, -5_818, -7_154,
    -8_540, -9_975, -11_455, -12_980, -14_548, -16_155, -17_799, -19_478, -21_189, -22_929, -24_694, -26_482, -28_289, -30_112, -31_947, -33_791,
    -35_640, -37_489, -39_336, -41_176, -43_006, -44_821, -46_617, -48_390, -50_137, -51_853, -53_534, -55_178, -56_778, -58_333, -59_838, -61_289,
    -62_684, -64_019, -65_290, -66_494, -67_629, -68_692, -69_679, -70_590, -71_420, -72_169, -72_835, -73_415, -73_908, -74_313, -74_630, -74_856,
    -74_992, 75_038,
];

/// cos(kπ/64) (k = 0..32)。
const COSINES: [f64; 32] = [
    1.0, 0.998_795_456_205_172_4, 0.995_184_726_672_196_9, 0.989_176_509_964_781, 0.980_785_280_403_230_4, 0.970_031_253_194_544,
    0.956_940_335_732_208_8, 0.941_544_065_183_020_8, 0.923_879_532_511_286_7, 0.903_989_293_123_443_3, 0.881_921_264_348_355,
    0.857_728_610_000_272_1, 0.831_469_612_302_545_2, 0.803_207_531_480_644_9, 0.773_010_453_362_737, 0.740_951_125_354_959_1,
    std::f64::consts::FRAC_1_SQRT_2, 0.671_558_954_847_018_3, 0.634_393_284_163_645_5, 0.595_699_304_492_433_5, 0.555_570_233_019_602_3,
    0.514_102_744_193_221_7, 0.471_396_736_825_997_8, 0.427_555_093_430_282_2, 0.382_683_432_365_089_84, 0.336_889_853_392_220_05,
    0.290_284_677_254_462_33, 0.242_980_179_903_263_98, 0.195_090_322_016_128_33, 0.146_730_474_455_361_75, 0.098_017_140_329_560_77,
    0.049_067_674_327_418_126,
];

/// 正か負の有限の `value` (単精度の正規の数の範囲) に最も近い単精度の数 (中央は偶数)。0 は 0。
///
/// # 契約
/// - 後: `value` を単精度に丸めた値 @test(narrow_is_the_nearest_single)
fn narrow(value: f64) -> f32 {
    if value == 0.0 {
        return 0.0;
    }
    let bits = value.abs().to_bits();
    // 仮数の下の 29 ビットを、中央なら上のビットが偶数になるように落とし、指数の基準の差 (1023 - 127) を引く。
    let odd = bits >> 29 & 1;
    let rounded = bits.wrapping_add(0x0fff_ffff).wrapping_add(odd) >> 29;
    let [a, b, c, d, ..] = rounded.wrapping_sub(896 << 23).to_le_bytes();
    f32::from_le_bytes([a, b, c, d]).copysign(if value < 0.0 { -1.0 } else { 1.0 })
}

/// 仕様の表の書き方の、小数 9 桁に丸めた値。
///
/// # 契約
/// - 後: `value` を小数 9 桁に丸めた十進の値に最も近い単精度の数 @test(narrow_is_the_nearest_single)
pub(super) fn decimal(value: f64) -> f32 {
    narrow((value * 1.0e9).round() / 1.0e9)
}

/// 四つずつの副帯域の値。
type Four = [f32; 4];

/// 周波数の並び: 四つずつの組にした副帯域の番号の、2 倍に 1 を足したもの。
const ORDER: [usize; 16] = [1, 7, 3, 5, 15, 9, 13, 11, 17, 23, 19, 21, 31, 25, 29, 27];

/// 角 (16 + r) と (48 + r) の余弦の並び。
#[derive(Clone, Copy, Debug)]
struct Row {
    low: [f32; 16],
    high: [f32; 16],
}

/// 合成の係数。
#[derive(Clone, Debug)]
pub(super) struct Kernel {
    /// r = 0..=15 の余弦。
    rows: Vec<Row>,
    /// 仕様の窓を、使う順の 16 個の 32 点に分けたもの。
    window: Vec<[f32; BANDS]>,
}

impl Kernel {
    /// 合成の係数の表。
    ///
    /// # 契約
    /// - 後: 角 (16 + r)nπ/64 と (48 + r)nπ/64 の余弦と、表 3-B.3 の窓 @test(terms_are_the_matrix)
    pub(super) fn new() -> Kernel {
        let row = |angle: usize| ORDER.map(|frequency| cosine(frequency.wrapping_mul(angle)));
        let rows = (0..16_usize).map(|r| Row { low: row(r.wrapping_add(16)), high: row(r.wrapping_add(48)) }).collect();
        // 後ろ半分は前半の折り返しで、64 の倍数のほかは符号が逆。
        let later = WINDOW.iter().rev().skip(1).zip(257_usize..).take(255);
        let later = later.map(|(value, at)| if at % 64 == 0 { *value } else { value.wrapping_neg() });
        let values: Vec<f32> = WINDOW.iter().copied().chain(later).map(|value| decimal(f64::from(value) / 65_536.0)).collect();
        Kernel { rows, window: values.as_chunks::<BANDS>().0.to_vec() }
    }
}

/// cos(kπ/64)。
///
/// # 契約
/// - 後: 角を 0〜π/2 に折り返した表の値の単精度の数 @test(terms_are_the_matrix)
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(usize) -> f32)]
fn cosine(angle: usize) -> f32 {
    let turn = angle % 128;
    let half = if turn > 64 { 128_usize.wrapping_sub(turn) } else { turn };
    let (at, minus) = if half > 32 { (64_usize.wrapping_sub(half), true) } else { (half, false) };
    let value = COSINES.get(at).copied().map_or(0.0, narrow);
    if minus { -value } else { value }
}

/// 四つずつの足し算。
///
/// # 契約
/// - 後: 位置ごとの和 @test(terms_are_the_matrix)
fn plus(a: Four, b: Four) -> Four {
    let ([a0, a1, a2, a3], [b0, b1, b2, b3]) = (a, b);
    [a0 + b0, a1 + b1, a2 + b2, a3 + b3]
}

/// 四つずつの引き算。
///
/// # 契約
/// - 後: 位置ごとの差 @test(terms_are_the_matrix)
fn minus(a: Four, b: Four) -> Four {
    plus(a, b.map(|value| -value))
}

/// 組ごとの積の和を、前の二つの項と後の二つの項に分けて足したもの。
///
/// # 契約
/// - 後: (前の和, 後の和)。組の順に足す @test(terms_are_the_matrix)
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(&[f32; _], &[Four]) -> (f32, f32))]
fn halves(cosines: &[f32; 16], groups: &[Four]) -> (f32, f32) {
    let (mut front, mut back) = (0.0, 0.0);
    for ([a, b, c, d], [x, y, z, w]) in cosines.as_chunks::<4>().0.iter().zip(groups) {
        front += b * y + a * x;
        back += d * w + c * z;
    }
    (front, back)
}

/// 合成の行列 V の 64 個の値 (V[i] は角 (16 + i) の余弦の和)。
type Terms = [[f32; BANDS]; 2];

/// `r` と `16 - r` の周りの、V の八つずつの値を `groups` (鏡の足し引きを済ませた副帯域の値) から作る。
///
/// # 契約
/// - 後: V の r・32 - r・32 + r・64 - r と 16 - r・16 + r・48 - r・48 + r @test(terms_are_the_matrix)
/// - 変える: out
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(&mut Terms, &[Row], usize, &[Four]))]
fn around(out: &mut Terms, rows: &[Row], r: usize, groups: &[Four]) {
    let Some(row) = rows.get(r) else { return };
    let (low, high) = (halves(&row.low, groups), halves(&row.high, groups));
    let (first, second) = (low.1 + low.0, high.1 + high.0);
    let (even, odd) = ((low.1 - low.0) * FRAC_1_SQRT_2, (high.1 - high.0) * FRAC_1_SQRT_2);
    let mirror = 16_usize.saturating_sub(r);
    for (place, value) in [(r, first), (mirror, even + odd)] {
        put(out, place, value);
        put(out, 32_usize.saturating_sub(place), -value);
    }
    for (place, value) in [(r, second), (mirror, even - odd)] {
        put(out, place.saturating_add(32), value);
        put(out, 64_usize.saturating_sub(place), value);
    }
}

/// V の `place` 番目に置く。
///
/// # 契約
/// - 後: 64 未満の位置の値だけが変わる @test(terms_are_the_matrix)
/// - 変える: out
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(&mut Terms, usize, f32))]
fn put(out: &mut Terms, place: usize, value: f32) {
    if let Some(term) = out.as_flattened_mut().get_mut(place) {
        *term = value;
    }
}

/// 合成の行列 V の値を、副帯域の値から作る。
///
/// # 契約
/// - 後: Σ cos((16 + i)(2k + 1)π/64) S[k]。V[16] は 0 @test(terms_are_the_matrix)
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(&[f32; _], &[Row]) -> Terms)]
fn terms(bands: &[f32; BANDS], rows: &[Row]) -> Terms {
    let [
        b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15, b16, b17, b18, b19, b20, b21, b22, b23, b24, b25, b26, b27, b28, b29, b30,
        b31,
    ] = *bands;
    let near = [[b0, b3, b1, b2], [b7, b4, b6, b5], [b8, b11, b9, b10], [b15, b12, b14, b13]];
    let far = [[b31, b28, b30, b29], [b24, b27, b25, b26], [b23, b20, b22, b21], [b16, b19, b17, b18]];
    let [n0, n1, n2, n3] = near;
    let [f0, f1, f2, f3] = far;
    let odd = [minus(n0, f0), minus(n1, f1), minus(n2, f2), minus(n3, f3)];
    let (p0, p1, p2, p3) = (plus(n0, f0), plus(n1, f1), plus(n2, f2), plus(n3, f3));
    let (q0, q1) = (plus(p0, p3), plus(p1, p2));
    let mut out = [[0.0; BANDS]; 2];
    for r in [1, 5, 9, 13] {
        around(&mut out, rows, r, &odd);
    }
    for r in [2, 6] {
        around(&mut out, rows, r, &[minus(p0, p3), minus(p1, p2)]);
    }
    around(&mut out, rows, 4, &[minus(q0, q1)]);
    let [s0, s1, s2, s3] = plus(q0, q1);
    // 残る V[0]・V[8] の周りは、同じ大きさの余弦を持つ副帯域を先に全て足し引きした二つの値から作る。
    let (d0, d2, v0, v2) = (s0 - s1, s2 - s3, s0 + s1, s2 + s3);
    let two = |angle: usize, x: f32, y: f32| cosine(angle) * x + cosine(angle.wrapping_mul(3)) * y;
    let zero = two(16, v0, v2);
    let (eight, forty) = (two(24, d0, d2), two(56, d0, d2));
    for (place, value) in [(0, zero), (32, -zero), (48, -v0 - v2), (8, eight), (24, -eight), (40, forty), (56, forty)] {
        put(&mut out, place, value);
    }
    out
}

/// 最も近い 16 ビットの整数 (中央は偶数、範囲の外は端)。
///
/// # 契約
/// - 後: `value` を i16 の範囲に切り詰め、最も近い整数に丸めた値 @test(samples_round_to_even_and_saturate)
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(f32) -> i16)]
fn sample(value: f32) -> i16 {
    // 1.5 * 2^23 を足すと、丸めた整数が仮数の下のビットに 2 の補数で現れる。
    let [low, high, ..] = (value.clamp(-32_768.0, 32_767.0) + 12_582_912.0).to_bits().to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// 一つのチャンネルの合成の途中。
#[derive(Clone, Debug)]
pub(super) struct Synthesis {
    /// 新しい順の 16 個の時刻の V。
    past: [Terms; 16],
}

impl Synthesis {
    /// 何も鳴っていない状態。
    ///
    /// # 契約
    /// - 後: 過去が全て 0 @test(frames_decode_to_the_measured_samples)
    pub(super) const fn new() -> Synthesis {
        Synthesis { past: [[[0.0; BANDS]; 2]; 16] }
    }

    /// 一つの時刻の 32 個の副帯域の値から、32 個の標本を作る。
    ///
    /// # 契約
    /// - 後: 偶数番目に新しい V の前半と奇数番目の後半に窓を掛け、別々に足してから合わせた標本 @test(frames_decode_to_the_measured_samples)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, &[f32; _], &Kernel) -> [i16; _])]
    pub(super) fn step(&mut self, bands: &[f32; BANDS], kernel: &Kernel) -> [i16; BANDS] {
        self.past.rotate_right(1);
        let [newest, ..] = &mut self.past;
        *newest = terms(bands, &kernel.rows);
        let (mut fronts, mut backs) = ([0.0; BANDS], [0.0; BANDS]);
        for ([[even, _], [_, odd]], [front, back]) in self.past.as_chunks::<2>().0.iter().zip(kernel.window.as_chunks::<2>().0) {
            add(&mut fronts, even, front);
            add(&mut backs, odd, back);
        }
        let mut out = [0; BANDS];
        for (out, (front, back)) in out.iter_mut().zip(fronts.iter().zip(backs)) {
            *out = sample(back + front);
        }
        out
    }
}

/// 窓を掛けた値を足す。
///
/// # 契約
/// - 後: 位置ごとに `terms` * `window` を足した和 @test(frames_decode_to_the_measured_samples)
/// - 変える: sums
///
/// 篩型で絞らない: 位置はどの値でも (表の長さと比べるだけ)
#[flux_rs::spec(fn(&mut [f32; _], &[f32; _], &[f32; _]))]
fn add(sums: &mut [f32; BANDS], terms: &[f32; BANDS], window: &[f32; BANDS]) {
    for (sum, (term, window)) in sums.iter_mut().zip(terms.iter().zip(window)) {
        *sum += window * term;
    }
}

#[cfg(test)]
mod tests;
