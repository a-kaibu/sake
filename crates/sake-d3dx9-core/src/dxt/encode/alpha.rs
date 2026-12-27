//! アルファの塊。

use super::*;

/// DXT2・3 の、画素ごとの 4 ビットのアルファ。
pub(super) fn explicit_alpha(alphas: &[f32; 16], dither: bool) -> [u8; 8] {
    let mut diffusion = Diffusion::<1>::new(dither);
    let mut word = 0u64;
    for ((at, index), &alpha) in (0u32..).zip(0usize..).zip(alphas) {
        let [value] = diffusion.with(index, [alpha]);
        let whole = quantized(value, 15.0) & 15;
        diffusion.spread(index, [chop::sub(value, chop::mul(f32::from(u8::clamped(whole)), 1.0 / 15.0))]);
        word |= u64::from(whole) << (at.saturating_mul(4) % 64);
    }
    word.to_le_bytes()
}

/// アルファを 0 から 255 の整数に丸める。
pub(super) fn byte(value: f32) -> u8 {
    u8::clamped(truncated(chop::add(chop::mul(value, 255.0), 0.5)))
}

/// アルファの端を当てはめるときの段の、(始めの端の重み, 終わりの端の重み)。`six` は 0 と 1 を別に持つ 6 段。
///
/// d3dx9_35 の 8 段の表は、終わりの端の重みの最後が 1 でなく 8/7 (guest/d3dxtexdxt.golden の 2 値の塊)。
pub(super) fn alpha_weights(six: bool) -> impl Iterator<Item = (f32, f32)> {
    let last: u8 = if six { 5 } else { 7 };
    (0..=last).map(move |step| {
        let far = if !six && step == last { 8 } else { step };
        (f32::from(last.saturating_sub(step)) / f32::from(last), f32::from(far) / f32::from(last))
    })
}

/// アルファの端の二つ。`x87` は呼び出し側の精度で 0 の方向へ丸める x87 (変数に置くたびに単精度にする)。
pub(super) fn alpha_ends(x87: Floats, alphas: &[f32; 16], six: bool) -> (f32, f32) {
    let wide = |value: f32| x87.single(value.to_bits()).wide();
    let stored = |value: Wide| f32::from_bits(value.single().bits());
    let (mut low, mut high) = (1.0f32, 0.0f32);
    for &alpha in alphas {
        if alpha < low && (!six || alpha > 0.0) {
            low = alpha;
        }
        if alpha > high && (!six || alpha < 1.0) {
            high = alpha;
        }
    }
    if six && low == high {
        high = 1.0;
    }
    let last = if six { 5.0 } else { 7.0 };
    for _ in 0..ROUNDS {
        let span = wide(high) - wide(low);
        if stored(span) < 1.0 / 256.0 {
            break;
        }
        let scale = stored(wide(last) / span);
        let levels: Vec<(f32, f32, f32)> = alpha_weights(six).map(|(near, far)| (stored(wide(far) * wide(high) + wide(near) * wide(low)), near, far)).collect();
        let (mut low_miss, mut high_miss, mut low_weight, mut high_weight) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for &alpha in alphas {
            let dot = stored((wide(alpha) - wide(low)) * wide(scale));
            // 6 段では、端より 0 か 1 に近い画素は当てはめに入れない。
            let index = if dot <= 0.0 {
                (!(six && alpha <= stored(wide(low) * wide(0.5)))).then_some(0)
            } else if dot >= last {
                (!(six && alpha >= stored((wide(high) + wide(1.0)) * wide(0.5)))).then(|| levels.len().saturating_sub(1))
            } else {
                usize::try_from(truncated(stored(wide(dot) + wide(0.5)))).ok()
            };
            if let Some(&(level, near, far)) = index.and_then(|index| levels.get(index)) {
                let miss = wide(stored(wide(alpha) - wide(level)));
                low_miss = stored(miss * wide(near) + wide(low_miss));
                low_weight = stored(wide(near) * wide(near) + wide(low_weight));
                high_miss = stored(miss * wide(far) + wide(high_miss));
                high_weight = stored(wide(far) * wide(far) + wide(high_weight));
            }
        }
        if low_weight > 0.0 {
            low = stored(wide(low) - wide(low_miss) / wide(low_weight));
        }
        if high_weight > 0.0 {
            high = stored(wide(high) - wide(high_miss) / wide(high_weight));
        }
        if low > high {
            std::mem::swap(&mut low, &mut high);
        }
        if stored(wide(low_miss) * wide(low_miss)) < 1.0 / 64.0 && stored(wide(high_miss) * wide(high_miss)) < 1.0 / 64.0 {
            break;
        }
    }
    (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0))
}

/// DXT4・5 の、端のアルファ二つと 3 ビットの番号 16 個。
pub(super) fn interpolated_alpha(x87: Floats, alphas: &[f32; 16], dither: bool) -> [u8; 8] {
    let mut diffusion = Diffusion::<1>::new(dither);
    let mut rounded = [0.0f32; 16];
    for (at, (&alpha, rounded)) in alphas.iter().zip(&mut rounded).enumerate() {
        let [value] = diffusion.with(at, [alpha]);
        *rounded = chop::mul(f32::from(byte(value)), 1.0 / 255.0);
        diffusion.spread(at, [chop::sub(value, *rounded)]);
    }
    let [first, ..] = rounded;
    let (mut low, mut high) = (first, first);
    for &value in &rounded {
        if value < low {
            low = value;
        } else if value > high {
            high = value;
        }
    }
    if low == 1.0 {
        return [0xFF, 0xFF, 0, 0, 0, 0, 0, 0];
    }
    let six = low == 0.0 || high == 1.0;
    let (start, end) = alpha_ends(x87, &rounded, six);
    let (start, end) = (byte(start), byte(end));
    if !six && start == end {
        return [start, end, 0, 0, 0, 0, 0, 0];
    }
    // 6 段は小さい端を、8 段は大きい端を先に書く。
    let (head, tail) = if six { (start, end) } else { (end, start) };
    let (from, to) = (f32::from(head) * (1.0 / 255.0), f32::from(tail) * (1.0 / 255.0));
    let last: u8 = if six { 5 } else { 7 };
    let scale = if from == to { 0.0 } else { f32::from(last) / (to - from) };
    let mix = |near: u8| (f32::from(last.saturating_sub(near)) * from + f32::from(near) * to) * (1.0 / f32::from(last));
    let mut diffusion = Diffusion::<1>::new(dither);
    let mut numbers = 0u64;
    for ((place, at), &alpha) in (0u32..).zip(0usize..).zip(alphas) {
        let [alpha] = diffusion.with(at, [alpha]);
        let dot = chop::mul(chop::sub(alpha, from), scale);
        let (number, level): (u64, f32) = if dot <= 0.0 {
            if six && alpha <= chop::mul(from, 0.5) { (6, 0.0) } else { (0, from) }
        } else if dot >= f32::from(last) {
            if six && alpha >= chop::mul(chop::add(to, 1.0), 0.5) { (7, 1.0) } else { (1, to) }
        } else {
            let step = u8::clamped(truncated(chop::add(dot, 0.5))).min(last);
            let number = if step == 0 {
                0
            } else if step == last {
                1
            } else {
                u64::from(step).saturating_add(1)
            };
            (number, mix(step))
        };
        diffusion.spread(at, [chop::sub(alpha, level)]);
        numbers |= number << (place.saturating_mul(3) % 64);
    }
    let [n0, n1, n2, n3, n4, n5, ..] = numbers.to_le_bytes();
    [head, tail, n0, n1, n2, n3, n4, n5]
}
