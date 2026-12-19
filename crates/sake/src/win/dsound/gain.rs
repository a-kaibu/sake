//! DirectSound の音量とパンを、ホストへ渡す PCM に適用する。

/// 振幅の倍率 1 を表す Q31 の値。
const ONE: i64 = 1 << 31;
/// 0.01 dB の減衰。round(2^31 × 10^(-1/2000))。
const STEP: i64 = 2_145_012_689;

/// # 契約
/// - 前: 0 ≦ value, gain ≦ ONE
/// - 後: value × gain / ONE を最も近い整数に丸める。積と丸めの和は i64 に収まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64) -> i64)]
const fn multiply(value: i64, gain: i64) -> i64 {
    value.saturating_mul(gain).saturating_add(ONE / 2) >> 31
}

/// # 契約
/// - 前: db は 0 以下、単位は百分の一 dB
/// - 後: 振幅比 10^(db/2000) の Q31 近似。-10000 以下は無音 @test(attenuation_matches_decibels)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32) -> i64)]
const fn gain(db: i32) -> i64 {
    if db <= -10_000 {
        return 0;
    }
    let mut exponent = db.unsigned_abs();
    let mut factor = STEP;
    let mut result = ONE;
    while exponent != 0 {
        if exponent & 1 != 0 {
            result = multiply(result, factor);
        }
        factor = multiply(factor, factor);
        exponent >>= 1;
    }
    result
}

/// # 契約
/// - 前: 0 ≦ gain ≦ ONE
/// - 後: 正負を対称に丸めて減衰させた標本。-32768 も絶対値を広げてから符号を戻す
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i16, i64) -> i16)]
fn scale(sample: i16, gain: i64) -> i16 {
    let magnitude = multiply(i64::from(sample.unsigned_abs()), gain);
    let signed = if sample < 0 { magnitude.saturating_neg() } else { magnitude };
    i16::try_from(signed).unwrap_or(sample)
}

/// # 契約
/// - 前: 8 ビット符号なし又は 16 ビット符号付きリトルエンディアンの PCM。モノラル又は左右順のステレオでフレーム単位に整列済み。volume は -10000..=0、pan は -10000..=10000
/// - 後: 音量に加え、正のパンは左を、負のパンは右を減衰する。モノラルはパンを無視する。無音の値は 8 ビットで 128、16 ビットで 0 @test(stereo_applies_volume_and_pan)
/// - 変える: bytes
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], u16, u16, i32, i32))]
pub(super) fn apply(bytes: &mut [u8], bits: u16, channels: u16, volume: i32, pan: i32) {
    let pan = if channels == 1 { 0 } else { pan };
    if volume == 0 && pan == 0 {
        return;
    }
    if volume == -10000 {
        bytes.fill(if bits == 8 { 128 } else { 0 });
        return;
    }
    let left = gain(volume.saturating_sub(pan.max(0)));
    let right = if pan == 0 { left } else { gain(volume.saturating_add(pan.min(0))) };
    if bits == 8 {
        for (i, byte) in bytes.iter_mut().enumerate() {
            let factor = if i % 2 == 0 { left } else { right };
            let value = i16::from(*byte).saturating_sub(128);
            *byte = u8::try_from(scale(value, factor).saturating_add(128)).unwrap_or(*byte);
        }
    } else {
        for (i, word) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let factor = if i % 2 == 0 { left } else { right };
            *word = scale(i16::from_le_bytes(*word), factor).to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ONE, apply, gain, scale};

    #[test]
    fn attenuation_matches_decibels() {
        assert_eq!(gain(0), ONE);
        assert_eq!(gain(-10_000), 0);
        // round(32768 × 10^(db/2000))。-6 dB はちょうど半分にはならない。
        for (db, expected) in [(-1, -32730), (-600, -16423), (-1000, -10362), (-2000, -3277), (-4000, -328)] {
            assert_eq!(scale(i16::MIN, gain(db)), expected);
        }
        let mut previous = ONE;
        for loss in 1_i32..=10_000 {
            let current = gain(-loss);
            assert!((0..previous).contains(&current));
            previous = current;
        }
    }

    #[test]
    fn mono_preserves_silence_and_ignores_pan() {
        let mut bytes = [0, 28, 128, 228, 255];
        let original = bytes;
        apply(&mut bytes, 8, 1, 0, 10_000);
        assert_eq!(bytes, original);
        apply(&mut bytes, 8, 1, -2000, -10_000);
        assert_eq!(bytes, [115, 118, 128, 138, 141]);
        apply(&mut bytes, 8, 1, -10_000, 0);
        assert_eq!(bytes, [128; 5]);
        let mut words = [0, 128, 255, 127, 0, 0];
        apply(&mut words, 16, 1, -10_000, 0);
        assert_eq!(words, [0; 6]);
    }

    #[test]
    fn stereo_applies_volume_and_pan() {
        let mut bytes = [0, 0, 255, 255];
        apply(&mut bytes, 8, 2, 0, -10_000);
        assert_eq!(bytes, [0, 128, 255, 128]);
        let mut words = [0, 128, 255, 127, 255, 127, 0, 128];
        let original = words;
        apply(&mut words, 16, 2, 0, 0);
        assert_eq!(words, original);
        apply(&mut words, 16, 2, 0, 10_000);
        assert_eq!(words, [0, 0, 255, 127, 0, 0, 0, 128]);
        // -20 dB に右寄せ 20 dB を重ねると左は 1/100、右は 1/10。
        let mut pcm = [10_000i16, -10_000, -10_000, 10_000].map(i16::to_le_bytes);
        apply(pcm.as_flattened_mut(), 16, 2, -2000, 2000);
        assert_eq!(pcm.map(i16::from_le_bytes), [100, -1000, -100, 1000]);
    }
}
