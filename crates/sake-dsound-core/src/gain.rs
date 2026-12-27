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

/// `attenuation` (百分の一 dB) の振幅を 16 ビットの整数へ切り捨てた値。
fn amplitude(attenuation: i32) -> f64 {
    libm::floor(65536.0 * libm::pow(10.0, f64::from(attenuation) / -2000.0))
}

/// 一次バッファが SetVolume の値から覚える音量。実機は 10 の段へ丸めた減衰を 16 ビットの振幅にし、同じ振幅になる
/// 一番小さい音の段を返す (0 から -10000 の全値を測った)。振幅が 0 になる値はどれも -9640。
///
/// # 契約
/// - 前: volume は -10000..=0
/// - 後: 0 は 0、他は -9640 から -10 の 10 の倍数で、大きい volume ほど小さくならない @test(primary_volume_matches_windows)
#[must_use]
pub fn primary_volume(volume: i32) -> i32 {
    if volume >= 0 {
        return 0;
    }
    // 5 を引いてから 10 の段へ切り捨てる。0 でない音量は少なくとも 1 段下がる。
    let attenuation = volume.max(-10_000).saturating_neg();
    let step = (attenuation.saturating_sub(5) / 10).saturating_mul(10).max(10);
    let level = amplitude(step);
    if level < 1.0 {
        return -9640;
    }
    // 振幅は音が小さいほど下がり 0 に着くので、同じ振幅の段はどこかで尽きる。
    let mut quietest = step;
    loop {
        let quieter = quietest.saturating_add(10);
        if amplitude(quieter) < level {
            return quietest.saturating_neg();
        }
        quietest = quieter;
    }
}

/// 正負を対称に丸めて減衰させた標本。-32768 も絶対値を広げてから符号を戻す。
fn scale(sample: i16, gain: i64) -> i16 {
    let magnitude = multiply(i64::from(sample.unsigned_abs()), gain);
    let signed = if sample < 0 { magnitude.saturating_neg() } else { magnitude };
    i16::clamped(signed)
}

/// PCM の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 標本のビット数。
    pub bits: u16,
    /// 話者の数。
    pub channels: u16,
}

/// 減衰 (1/100 dB)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// 音量。
    pub volume: i32,
    /// 左右。
    pub pan: i32,
}

/// # 契約
/// - 前: 8 ビット符号なし又は 16 ビット符号付きリトルエンディアンの PCM。モノラル又は左右順のステレオでフレーム単位に整列済み。volume は -10000..=0、pan は -10000..=10000
/// - 後: 音量に加え、正のパンは左を、負のパンは右を減衰する。モノラルはパンを無視する。無音の値は 8 ビットで 128、16 ビットで 0 @test(stereo_applies_volume_and_pan)
#[flux_rs::spec(fn(&mut [u8], Shape, Level))]
pub fn apply(bytes: &mut [u8], shape: Shape, level: Level) {
    let Shape { bits, channels } = shape;
    let Level { volume, pan } = level;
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
