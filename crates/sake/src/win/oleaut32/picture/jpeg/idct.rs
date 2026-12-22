//! 整数の精密な逆 DCT (jidctint.c の jpeg_idct_islow)。

use super::{BLOCK, EDGE};

/// 逆 DCT の固定小数点の定数 (CONST_BITS 13)。
const FIX_0_298631336: i32 = 2446;
const FIX_0_390180644: i32 = 3196;
const FIX_0_541196100: i32 = 4433;
const FIX_0_765366865: i32 = 6270;
const FIX_0_899976223: i32 = 7373;
const FIX_1_175875602: i32 = 9633;
const FIX_1_501321110: i32 = 12299;
const FIX_1_847759065: i32 = 15137;
const FIX_1_961570560: i32 = 16069;
const FIX_2_053119869: i32 = 16819;
const FIX_2_562915447: i32 = 20995;
const FIX_3_072711026: i32 = 25172;
/// 定数の小数のビット。
const CONST_BITS: u32 = 13;
/// 一段目の後に残す小数のビット。
const PASS1_BITS: u32 = 2;

/// `x` を `n` ビット右へずらして丸める (jpeglib の DESCALE)。
///
/// # 契約
/// - 後: (x + 2^(n-1)) を算術で n ビット右へずらした値 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32, u32) -> i32)]
const fn descale(x: i32, n: u32) -> i32 {
    x.wrapping_add(1i32.wrapping_shl(n.wrapping_sub(1))).wrapping_shr(n)
}

/// 逆 DCT の後の値を標本にする (jdmaster.c の prepare_range_limit_table の、IDCT の後の表を 1023 で
/// 切った位置で引く)。
///
/// # 契約
/// - 後: x & 1023 が 128 未満なら +128、512 未満なら 255、896 未満なら 0、他は -896 した値 @test(range_limit_wraps_like_libjpeg) @kani(ole_picture_samples)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32) -> u8)]
pub(super) fn range_limit(x: i32) -> u8 {
    let x = x & 1023;
    let value = if x < 128 {
        x.wrapping_add(128)
    } else if x < 512 {
        255
    } else if x < 896 {
        0
    } else {
        x.wrapping_sub(896)
    };
    u8::try_from(value).unwrap_or(u8::MAX)
}

/// 一次元の逆 DCT の偶数と奇数の部分 (jidctint.c の一段)。8 つの入力から、0 と 7、1 と 6、2 と 5、3 と 4 の
/// 位置の (和の元、差の元) を返す。偶数の部分は入力の 0 と 4 を CONST_BITS だけずらす。
///
/// # 契約
/// - 後: [tmp10, tmp11, tmp12, tmp13] と [tmp3, tmp2, tmp1, tmp0] (jidctint.c と同じ式、32 ビットで巡る) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; _]) -> ([i32; 4], [i32; 4]))]
const fn butterfly(input: [i32; EDGE]) -> ([i32; 4], [i32; 4]) {
    let [i0, i1, i2, i3, i4, i5, i6, i7] = input;
    let z1 = i2.wrapping_add(i6).wrapping_mul(FIX_0_541196100);
    let tmp2 = z1.wrapping_add(i6.wrapping_mul(FIX_1_847759065.wrapping_neg()));
    let tmp3 = z1.wrapping_add(i2.wrapping_mul(FIX_0_765366865));
    let tmp0 = i0.wrapping_add(i4).wrapping_shl(CONST_BITS);
    let tmp1 = i0.wrapping_sub(i4).wrapping_shl(CONST_BITS);
    let even = [tmp0.wrapping_add(tmp3), tmp1.wrapping_add(tmp2), tmp1.wrapping_sub(tmp2), tmp0.wrapping_sub(tmp3)];
    let (o0, o1, o2, o3) = (i7, i5, i3, i1);
    let z1 = o0.wrapping_add(o3);
    let z2 = o1.wrapping_add(o2);
    let z3 = o0.wrapping_add(o2);
    let z4 = o1.wrapping_add(o3);
    let z5 = z3.wrapping_add(z4).wrapping_mul(FIX_1_175875602);
    let t0 = o0.wrapping_mul(FIX_0_298631336);
    let t1 = o1.wrapping_mul(FIX_2_053119869);
    let t2 = o2.wrapping_mul(FIX_3_072711026);
    let t3 = o3.wrapping_mul(FIX_1_501321110);
    let z1 = z1.wrapping_mul(FIX_0_899976223.wrapping_neg());
    let z2 = z2.wrapping_mul(FIX_2_562915447.wrapping_neg());
    let z3 = z3.wrapping_mul(FIX_1_961570560.wrapping_neg()).wrapping_add(z5);
    let z4 = z4.wrapping_mul(FIX_0_390180644.wrapping_neg()).wrapping_add(z5);
    let odd = [
        t3.wrapping_add(z1).wrapping_add(z4),
        t2.wrapping_add(z2).wrapping_add(z3),
        t1.wrapping_add(z2).wrapping_add(z4),
        t0.wrapping_add(z1).wrapping_add(z3),
    ];
    (even, odd)
}

/// 一次元の逆 DCT の 8 つの出力 (descale の前)。
///
/// # 契約
/// - 後: 出力の位置 k の値 (k < 4 は even[k] + odd[k]、k >= 4 は even[7-k] - odd[7-k]) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; _]) -> [i32; _])]
const fn idct_line(input: [i32; EDGE]) -> [i32; EDGE] {
    let ([e0, e1, e2, e3], [d0, d1, d2, d3]) = butterfly(input);
    [
        e0.wrapping_add(d0),
        e1.wrapping_add(d1),
        e2.wrapping_add(d2),
        e3.wrapping_add(d3),
        e3.wrapping_sub(d3),
        e2.wrapping_sub(d2),
        e1.wrapping_sub(d1),
        e0.wrapping_sub(d0),
    ]
}

/// 量子化を戻した係数の区画 (区画の中の位置の順) を標本の 8x8 にする (jidctint.c の jpeg_idct_islow)。
///
/// # 契約
/// - 後: 列ごとの一段目 (CONST_BITS - PASS1_BITS で丸める) と行ごとの二段目 (CONST_BITS + PASS1_BITS + 3 で丸めて
///   範囲の表で引く) の標本を行の順に @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[i32; _]) -> [u8; _])]
pub(super) fn idct(coefficients: &[i32; BLOCK]) -> [u8; BLOCK] {
    let mut work = [0i32; BLOCK];
    for column in 0..EDGE {
        let mut input = [0i32; EDGE];
        for (row, slot) in input.iter_mut().enumerate() {
            *slot = coefficients.get(row.wrapping_mul(EDGE).wrapping_add(column)).copied().unwrap_or(0);
        }
        for (row, value) in idct_line(input).into_iter().enumerate() {
            if let Some(slot) = work.get_mut(row.wrapping_mul(EDGE).wrapping_add(column)) {
                *slot = descale(value, CONST_BITS.wrapping_sub(PASS1_BITS));
            }
        }
    }
    let mut out = [0u8; BLOCK];
    for (line, target) in work.as_chunks::<EDGE>().0.iter().zip(out.as_chunks_mut::<EDGE>().0.iter_mut()) {
        for (slot, value) in target.iter_mut().zip(idct_line(*line)) {
            *slot = range_limit(descale(value, CONST_BITS.wrapping_add(PASS1_BITS).wrapping_add(3)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::range_limit;

    #[test]
    fn range_limit_wraps_like_libjpeg() {
        assert_eq!(range_limit(-128), 0);
        assert_eq!(range_limit(-129), 0);
        assert_eq!(range_limit(-512), 0);
        assert_eq!(range_limit(-513), 255);
        assert_eq!(range_limit(0), 128);
        assert_eq!(range_limit(127), 255);
        assert_eq!(range_limit(511), 255);
        assert_eq!(range_limit(512), 0);
        assert_eq!(range_limit(-1), 127);
    }
}
