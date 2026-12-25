//! DirectSound の音量とパンを、ホストへ渡す PCM に適用する。

use sake_num::Clamped;

/// 振幅の倍率 1 を表す Q31 の値。
const ONE: i64 = 1 << 31;
/// 0.01 dB の減衰。round(2^31 × 10^(-1/2000))。
const STEP: i64 = 2_145_012_689;

/// value × gain / ONE を最も近い整数に丸める。積と丸めの和は i64 に収まる。
const fn multiply(value: i64, gain: i64) -> i64 {
    value.saturating_mul(gain).saturating_add(ONE / 2) >> 31
}

/// # 契約
/// - 前: db は 0 以下、単位は百分の一 dB
/// - 後: 振幅比 10^(db/2000) の Q31 近似。-10000 以下は無音 @test(attenuation_matches_decibels)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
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

/// 正負を対称に丸めて減衰させた標本。-32768 も絶対値を広げてから符号を戻す。
fn scale(sample: i16, gain: i64) -> i16 {
    let magnitude = multiply(i64::from(sample.unsigned_abs()), gain);
    let signed = if sample < 0 { magnitude.saturating_neg() } else { magnitude };
    i16::clamped(signed)
}

/// # 契約
/// - 前: 8 ビット符号なし又は 16 ビット符号付きリトルエンディアンの PCM。モノラル又は左右順のステレオでフレーム単位に整列済み。volume は -10000..=0、pan は -10000..=10000
/// - 後: 音量に加え、正のパンは左を、負のパンは右を減衰する。モノラルはパンを無視する。無音の値は 8 ビットで 128、16 ビットで 0 @test(stereo_applies_volume_and_pan)
/// - 変える: bytes
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut [u8], u16, u16, i32, i32))]
pub fn apply(bytes: &mut [u8], bits: u16, channels: u16, volume: i32, pan: i32) {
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
            *byte = u8::clamped(scale(value, factor).saturating_add(128));
        }
    } else {
        for (i, word) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let factor = if i % 2 == 0 { left } else { right };
            *word = scale(i16::from_le_bytes(*word), factor).to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests;
