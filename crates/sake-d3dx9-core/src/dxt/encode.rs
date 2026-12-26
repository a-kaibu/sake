//! 一つの塊の圧縮。色の端は輝度の重みを掛けた色にニュートン法で当てはめ、番号は端を結ぶ線への射影で選ぶ。アルファは 4 ビットへの
//! 丸めか、端をニュートン法で当てはめた補間。x87 の単精度の計算で、繰り返しの中は 0 の方向へ丸める
//! (kikizake の D3DX9.LOAD.DXTENC)。

use sake_float::Floats;
use sake_num::Clamped;
use sake_float::Wide;
use sake_raster::single::floor_i32;

use super::arithmetic as chop;
use super::{Block, Codec};

/// 赤・緑・青。
type Color = [f32; 3];

/// 輝度の重み (緑を 1 とする) と、その逆数。
const WEIGHT: Color = [0.2125 / 0.7154, 1.0, 0.0721 / 0.7154];
const UNWEIGHT: Color = [0.7154 / 0.2125, 1.0, 0.7154 / 0.0721];
/// 565 の各成分の最大。
const TOPS: Color = [31.0, 63.0, 31.0];
/// ニュートン法の回数の上限。
const ROUNDS: u32 = 8;

/// DXT1 の塊の色の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Steps {
    /// 3 色と透明な黒。
    Three,
    /// 4 色。
    Four,
}

impl Steps {
    /// 端の間の段の (始めの端の重み, 終わりの端の重み)。
    const fn weights(self) -> &'static [(f32, f32)] {
        match self {
            Steps::Three => &[(1.0, 0.0), (0.5, 0.5), (0.0, 1.0)],
            Steps::Four => &[(1.0, 0.0), (2.0 / 3.0, 1.0 / 3.0), (1.0 / 3.0, 2.0 / 3.0), (0.0, 1.0)],
        }
    }

    /// 始めの端から数えた段の、塊に書く番号。
    const fn numbers(self) -> &'static [u32] {
        match self {
            Steps::Three => &[0, 2, 1],
            Steps::Four => &[0, 2, 3, 1],
        }
    }

    /// 段の番号の最大。
    const fn last(self) -> f32 {
        match self {
            Steps::Three => 2.0,
            Steps::Four => 3.0,
        }
    }
}

/// 誤差拡散 (Floyd-Steinberg): 塊の中で、右・左下・下・右下へ誤差の 7・3・5・1/16 を配る。ディザ無しは何も足さない。
struct Diffusion<const N: usize> {
    on: bool,
    carried: [[f32; N]; 16],
}

impl<const N: usize> Diffusion<N> {
    const fn new(on: bool) -> Self {
        Diffusion { on, carried: [[0.0; N]; 16] }
    }

    /// `at` 番目の画素の値に、配られた誤差を足したもの。
    fn with(&self, at: usize, value: [f32; N]) -> [f32; N] {
        match self.carried.get(at) {
            Some(carried) if self.on => {
                let mut value = value;
                for (value, carried) in value.iter_mut().zip(carried) {
                    *value = chop::add(*value, *carried);
                }
                value
            }
            _ => value,
        }
    }

    /// `at` 番目の画素の誤差 `miss` を配る。
    fn spread(&mut self, at: usize, miss: [f32; N]) {
        if !self.on {
            return;
        }
        let column = at % 4;
        let below = at < 12;
        let shares = [(column != 3, 1, 7.0), (below && column != 0, 3, 3.0), (below, 4, 5.0), (below && column != 3, 5, 1.0)];
        for (reaches, step, sixteenths) in shares {
            if let Some(carried) = self.carried.get_mut(at.saturating_add(step)).filter(|_| reaches) {
                for (carried, miss) in carried.iter_mut().zip(miss) {
                    *carried = chop::add(*carried, chop::mul(miss, sixteenths / 16.0));
                }
            }
        }
    }
}

/// `block` の画素 (A・R・G・B) を `codec` の塊にして `out` に足す。`dither` は誤差拡散。d3dx が表の外を読む塊は `None`。
pub(super) fn block(x87: Floats, codec: Codec, mut block: Block, dither: bool, out: &mut Vec<u8>) -> Option<()> {
    if codec.premultiplied() {
        block = block.map(|[alpha, red, green, blue]| [alpha, red * alpha, green * alpha, blue * alpha]);
    }
    let mut alphas = block.map(|[alpha, ..]| alpha);
    let steps = match codec {
        Codec::Dxt1 => {
            // 1 ビットの透明も誤差を配ってから決める。
            alphas = whole(&alphas, dither);
            for ([alpha, ..], keyed) in block.iter_mut().zip(alphas) {
                *alpha = keyed;
            }
            let keyed = alphas.iter().filter(|alpha| **alpha < 0.5).count();
            if keyed == alphas.len() {
                out.extend_from_slice(&[0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
                return Some(());
            }
            if keyed > 0 { Steps::Three } else { Steps::Four }
        }
        Codec::Dxt2 | Codec::Dxt3 => {
            out.extend_from_slice(&explicit_alpha(&alphas, dither));
            Steps::Four
        }
        Codec::Dxt4 | Codec::Dxt5 => {
            out.extend_from_slice(&interpolated_alpha(x87, &alphas, dither));
            Steps::Four
        }
    };
    // 色の誤差を配る重みになる透明度は、DXT1 の他では 1 (guest/d3dxtexdxt.golden の DXT2 から 4 の、4 の倍数でない段)。
    if codec != Codec::Dxt1 {
        block = block.map(|[_, red, green, blue]| [1.0, red, green, blue]);
    }
    out.extend_from_slice(&color(&block, steps, dither)?);
    Some(())
}

/// 0 の方向へ丸めた整数。負の値と NaN は 0。
fn truncated(value: f32) -> u32 {
    u32::clamped(floor_i32(f64::from(value)))
}

/// 0 から 1 に止めた値を 0 から `top` の整数に丸める。
fn quantized(value: f32, top: f32) -> u32 {
    truncated(chop::add(chop::mul(value.clamp(0.0, 1.0), top), 0.5))
}

/// 透明度を 0 か 1 に丸める (ディザ無しはそのまま返す)。
fn whole(alphas: &[f32; 16], dither: bool) -> [f32; 16] {
    if !dither {
        return *alphas;
    }
    let mut diffusion = Diffusion::<1>::new(true);
    let mut made = *alphas;
    for (at, alpha) in made.iter_mut().enumerate() {
        let [value] = diffusion.with(at, [*alpha]);
        *alpha = f32::from(u8::clamped(truncated(chop::add(value, 0.5))));
        diffusion.spread(at, [chop::sub(value, *alpha)]);
    }
    made
}

/// 色を 565 の語にする。
fn packed([red, green, blue]: Color) -> u16 {
    let word = quantized(red, 31.0) << 11 | quantized(green, 63.0) << 5 | quantized(blue, 31.0);
    let [low, high, ..] = word.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 色の塊の 8 バイト。
const fn bytes(first: u16, second: u16, numbers: u32) -> [u8; 8] {
    let [a0, a1] = first.to_le_bytes();
    let [b0, b1] = second.to_le_bytes();
    let [n0, n1, n2, n3] = numbers.to_le_bytes();
    [a0, a1, b0, b1, n0, n1, n2, n3]
}

fn each(left: Color, right: Color, with: impl Fn(f32, f32) -> f32) -> Color {
    let [a, b, c] = left;
    let [d, e, f] = right;
    [with(a, d), with(b, e), with(c, f)]
}

/// 色の塊。
fn color(block: &Block, steps: Steps, dither: bool) -> Option<[u8; 8]> {
    let colors = block.map(|[_, red, green, blue]| [red, green, blue]);
    let (start, end) = ends(&points(block, dither), steps)?;
    let first = packed(each(start, UNWEIGHT, |value, weight| value * weight));
    let second = packed(each(end, UNWEIGHT, |value, weight| value * weight));
    if steps == Steps::Four && first == second {
        return Some(bytes(first, second, 0));
    }
    let weighted = |word: u16| each(super::unpacked(word), WEIGHT, |value, weight| value * weight);
    // 3 色は小さい語を、4 色は大きい語を先に置く。
    let swapped = (steps == Steps::Three) != (first <= second);
    let (low, high) = if swapped { (second, first) } else { (first, second) };
    let (from, to) = (weighted(low), weighted(high));
    let direction = each(to, from, |to, from| to - from);
    let [dr, dg, db] = direction;
    let scale = if first == second { 0.0 } else { steps.last() / (dr * dr + dg * dg + db * db) };
    let direction = direction.map(|value| value * scale);
    // 塊の番号ごとの色。
    let shades: [Color; 4] = [from, to, each(from, to, |from, to| from + (to - from) * if steps == Steps::Three { 0.5 } else { 1.0 / 3.0 }), each(from, to, |from, to| from + (to - from) * (2.0 / 3.0))];
    let mut diffusion = Diffusion::<3>::new(dither);
    let mut numbers = 0u32;
    for (at, (&[alpha, ..], color)) in block.iter().zip(colors).enumerate() {
        let number = if steps == Steps::Three && alpha < 0.5 {
            3
        } else {
            let point = diffusion.with(at, each(color, WEIGHT, chop::mul));
            let dot = projected(point, from, direction);
            let number = if dot <= 0.0 {
                0
            } else if dot >= steps.last() {
                1
            } else {
                let step = usize::try_from(truncated(chop::add(dot, 0.5))).ok()?;
                *steps.numbers().get(step)?
            };
            let shade = *shades.get(usize::try_from(number).ok()?)?;
            diffusion.spread(at, each(point, shade, |point, shade| chop::mul(alpha, chop::sub(point, shade))));
            number
        };
        numbers = number << 30 | numbers >> 2;
    }
    Some(bytes(low, high, numbers))
}

/// 565 に丸めた色に輝度の重みを掛けた点。
fn points(block: &Block, dither: bool) -> [Color; 16] {
    let mut diffusion = Diffusion::<3>::new(dither);
    let mut made = [[0.0; 3]; 16];
    for (at, (&[alpha, red, green, blue], point)) in block.iter().zip(&mut made).enumerate() {
        let color = diffusion.with(at, [red, green, blue]);
        let rounded = each(color, TOPS, |value, top| {
            chop::mul(f32::from(u8::clamped(truncated(chop::add(chop::mul(value, top), 0.5)))), 1.0 / top)
        });
        diffusion.spread(at, each(color, rounded, |color, rounded| chop::mul(alpha, chop::sub(color, rounded))));
        *point = each(rounded, WEIGHT, chop::mul);
    }
    made
}

/// `from` からの差の、`direction` との内積 (緑・赤・青の順に足す)。
fn projected([red, green, blue]: Color, [from_red, from_green, from_blue]: Color, [by_red, by_green, by_blue]: Color) -> f32 {
    let green = chop::mul(chop::sub(green, from_green), by_green);
    let red = chop::mul(chop::sub(red, from_red), by_red);
    let blue = chop::mul(chop::sub(blue, from_blue), by_blue);
    chop::add(chop::add(green, red), blue)
}

/// 点の外接する箱の対角線のうち、点の散らばりに合うもの。
fn diagonal(points: &[Color; 16]) -> (Color, Color) {
    let mut low = WEIGHT;
    let mut high = [0.0; 3];
    for point in points {
        low = each(*point, low, |value, low| if value < low { value } else { low });
        high = each(*point, high, |value, high| if value > high { value } else { high });
    }
    (low, high)
}

/// 色の端の二つ。
fn ends(points: &[Color; 16], steps: Steps) -> Option<(Color, Color)> {
    let (mut low, mut high) = diagonal(points);
    let span = each(high, low, |high, low| high - low);
    let [sr, sg, sb] = span;
    let length = sr * sr + sg * sg + sb * sb;
    if length < f32::MIN_POSITIVE {
        return Some((low, high));
    }
    let inverse = 1.0 / length;
    let direction = span.map(|value| value * inverse);
    let middle = each(low, high, f32::midpoint);
    let mut spread = [0.0f32; 4];
    for point in points {
        let [r, g, b] = each(each(*point, middle, |value, middle| value - middle), direction, |value, direction| value * direction);
        for (sum, along) in spread.iter_mut().zip([r + g + b, r + g - b, r - g + b, r - g - b]) {
            *sum += along * along;
        }
    }
    let mut best = (0u32, 0.0f32);
    for (index, value) in (0u32..).zip(spread) {
        if value > best.1 {
            best = (index, value);
        }
    }
    let [_, low_green, low_blue] = &mut low;
    let [_, high_green, high_blue] = &mut high;
    if best.0 & 2 != 0 {
        std::mem::swap(low_green, high_green);
    }
    if best.0 & 1 != 0 {
        std::mem::swap(low_blue, high_blue);
    }
    if length < 1.0 / 4096.0 {
        return Some((low, high));
    }
    for _ in 0..ROUNDS {
        if !refined(points, steps, &mut low, &mut high)? {
            break;
        }
    }
    Some((low, high))
}

/// ニュートン法の一回。続けるなら `true`。
fn refined(points: &[Color; 16], steps: Steps, low: &mut Color, high: &mut Color) -> Option<bool> {
    let levels: Vec<Color> = steps.weights().iter().map(|&(near, far)| each(*high, *low, |high, low| chop::add(chop::mul(far, high), chop::mul(low, near)))).collect();
    let span = each(*high, *low, chop::sub);
    let [sr, sg, sb] = span;
    let length = chop::add(chop::add(chop::mul(sr, sr), chop::mul(sg, sg)), chop::mul(sb, sb));
    if length < 1.0 / 4096.0 {
        return Some(false);
    }
    let scale = chop::div(steps.last(), length);
    let direction = span.map(|value| chop::mul(value, scale));
    let (mut low_weight, mut high_weight) = (0.0f32, 0.0f32);
    let (mut low_miss, mut high_miss) = ([0.0f32; 3], [0.0f32; 3]);
    for &point in points {
        let dot = projected(point, *low, direction);
        // d3dx は 0 より小さいかを確かめずに表を引く。番号が負になる値は表の外。
        let index = if steps.last() > dot {
            let sum = chop::add(dot, 0.5);
            if sum <= -1.0 {
                return None;
            }
            usize::try_from(truncated(sum)).ok()?
        } else {
            steps.weights().len().checked_sub(1)?
        };
        let level = *levels.get(index)?;
        let (near, far) = *steps.weights().get(index)?;
        let miss = each(level, point, chop::sub);
        let near_eighth = chop::mul(near, 1.0 / 8.0);
        let far_eighth = chop::mul(1.0 / 8.0, far);
        low_weight = chop::add(chop::mul(near, near_eighth), low_weight);
        low_miss = each(miss, low_miss, |miss, sum| chop::add(chop::mul(near_eighth, miss), sum));
        high_weight = chop::add(chop::mul(far_eighth, far), high_weight);
        high_miss = each(miss, high_miss, |miss, sum| chop::add(chop::mul(far_eighth, miss), sum));
    }
    if low_weight > 0.0 {
        let by = -chop::div(1.0, low_weight);
        *low = each(*low, low_miss, |value, miss| chop::add(chop::mul(by, miss), value));
    }
    if high_weight > 0.0 {
        let by = -chop::div(1.0, high_weight);
        *high = each(*high, high_miss, |value, miss| chop::add(chop::mul(by, miss), value));
    }
    let small = (0.25 / 64.0) * (0.25 / 64.0);
    Some(!low_miss.iter().chain(&high_miss).all(|miss| chop::mul(*miss, *miss) < small))
}

/// DXT2・3 の、画素ごとの 4 ビットのアルファ。
fn explicit_alpha(alphas: &[f32; 16], dither: bool) -> [u8; 8] {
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
fn byte(value: f32) -> u8 {
    u8::clamped(truncated(chop::add(chop::mul(value, 255.0), 0.5)))
}

/// アルファの端を当てはめるときの段の、(始めの端の重み, 終わりの端の重み)。`six` は 0 と 1 を別に持つ 6 段。
///
/// d3dx9_35 の 8 段の表は、終わりの端の重みの最後が 1 でなく 8/7 (guest/d3dxtexdxt.golden の 2 値の塊)。
fn alpha_weights(six: bool) -> impl Iterator<Item = (f32, f32)> {
    let last: u8 = if six { 5 } else { 7 };
    (0..=last).map(move |step| {
        let far = if !six && step == last { 8 } else { step };
        (f32::from(last.saturating_sub(step)) / f32::from(last), f32::from(far) / f32::from(last))
    })
}

/// アルファの端の二つ。`x87` は呼び出し側の精度で 0 の方向へ丸める x87 (変数に置くたびに単精度にする)。
fn alpha_ends(x87: Floats, alphas: &[f32; 16], six: bool) -> (f32, f32) {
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
fn interpolated_alpha(x87: Floats, alphas: &[f32; 16], dither: bool) -> [u8; 8] {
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
