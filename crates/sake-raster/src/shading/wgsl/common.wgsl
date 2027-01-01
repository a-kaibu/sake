alias Reg = array<vec4<u32>, 4>;

var<private> depth: vec4<u32>;
var<private> kept: vec4<u32>;

fn given_word(word: u32) -> vec4<u32> {
    return vec4<u32>(word);
}

fn truth(value: vec4<bool>) -> vec4<u32> {
    return select(vec4<u32>(), vec4<u32>(0xffffffffu), value);
}

fn choose(mask: vec4<u32>, new_value: vec4<u32>, old_value: vec4<u32>) -> vec4<u32> {
    return (new_value & mask) | (old_value & ~mask);
}

// 正規の数より小さい値は、符号だけを残した 0 にする。
fn flush(word: vec4<u32>) -> vec4<u32> {
    return select(word, word & vec4<u32>(0x80000000u), (word & vec4<u32>(0x7f800000u)) == vec4<u32>());
}

fn real(word: vec4<u32>) -> vec4<f32> {
    return bitcast<vec4<f32>>(flush(word));
}

fn stored_word(value: vec4<f32>) -> vec4<u32> {
    return flush(bitcast<vec4<u32>>(value));
}

fn is_nan(word: vec4<u32>) -> vec4<bool> {
    return (word & vec4<u32>(0x7fffffffu)) > vec4<u32>(0x7f800000u);
}

fn negated(word: vec4<u32>) -> vec4<u32> {
    return flush(word) ^ vec4<u32>(0x80000000u);
}

fn magnitude(word: vec4<u32>) -> vec4<u32> {
    return flush(word) & vec4<u32>(0x7fffffffu);
}

fn negative_magnitude(word: vec4<u32>) -> vec4<u32> {
    return flush(word) | vec4<u32>(0x80000000u);
}

// 0 より大きい値は 1 まで、他 (数でない値を含む) は 0。
fn unit(word: vec4<u32>) -> vec4<u32> {
    let value = flush(word);
    let positive = (value > vec4<u32>()) & (value <= vec4<u32>(0x7f800000u));
    return select(vec4<u32>(), min(value, vec4<u32>(0x3f800000u)), positive);
}

fn added(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return stored_word(real(a) + real(b));
}

fn multiplied(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return stored_word(real(a) * real(b));
}

fn divided_one(a: u32, b: u32) -> u32 {
    let top = a & 0x7fffffffu;
    let bottom = b & 0x7fffffffu;
    let sign_bit = (a ^ b) & 0x80000000u;
    if top > 0x7f800000u || bottom > 0x7f800000u || (top == 0u && bottom == 0u) || (top == 0x7f800000u && bottom == 0x7f800000u) {
        return 0x7fc00000u;
    }
    if bottom == 0u || top == 0x7f800000u {
        return sign_bit | 0x7f800000u;
    }
    if top == 0u || bottom == 0x7f800000u {
        return sign_bit;
    }
    return bitcast<u32>(bitcast<f32>(a) / bitcast<f32>(b));
}

fn divided(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    let top = flush(a);
    let bottom = flush(b);
    return flush(vec4<u32>(divided_one(top.x, bottom.x), divided_one(top.y, bottom.y), divided_one(top.z, bottom.z), divided_one(top.w, bottom.w)));
}

fn ordered(a: vec4<u32>, b: vec4<u32>) -> vec4<bool> {
    return !is_nan(a) & !is_nan(b);
}

fn equal(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return truth(ordered(a, b) & (real(a) == real(b)));
}

fn unequal(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return ~equal(a, b);
}

fn less(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return truth(ordered(a, b) & (real(a) < real(b)));
}

fn at_least(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return truth(ordered(a, b) & (real(a) >= real(b)));
}

// 片方が数でなければ、他方を返す。
fn smaller(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    let first = flush(a);
    let second = flush(b);
    return select(select(second, first, (real(a) < real(b)) | is_nan(second)), second, is_nan(first));
}

fn larger(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    let first = flush(a);
    let second = flush(b);
    return select(select(second, first, (real(a) > real(b)) | is_nan(second)), second, is_nan(first));
}

fn less_int(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return truth(bitcast<vec4<i32>>(a) < bitcast<vec4<i32>>(b));
}

fn at_least_int(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return truth(bitcast<vec4<i32>>(a) >= bitcast<vec4<i32>>(b));
}

fn smaller_int(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return bitcast<vec4<u32>>(min(bitcast<vec4<i32>>(a), bitcast<vec4<i32>>(b)));
}

fn larger_int(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return bitcast<vec4<u32>>(max(bitcast<vec4<i32>>(a), bitcast<vec4<i32>>(b)));
}

// 32 ビットの積の上の半分を、16 ビットずつの積から組み立てる。
fn unsigned_high(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    let low = vec4<u32>(0xffffu);
    let half = vec4<u32>(16u);
    let a0 = a & low;
    let a1 = a >> half;
    let b0 = b & low;
    let b1 = b >> half;
    let cross = a1 * b0 + ((a0 * b0) >> half);
    let other = a0 * b1 + (cross & low);
    return a1 * b1 + (cross >> half) + (other >> half);
}

fn signed_high(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    let sign = vec4<u32>(31u);
    return unsigned_high(a, b) - (b & (vec4<u32>() - (a >> sign))) - (a & (vec4<u32>() - (b >> sign)));
}

fn quotient(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return select(a / max(b, vec4<u32>(1u)), vec4<u32>(0xffffffffu), b == vec4<u32>());
}

fn remainder(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return select(a % max(b, vec4<u32>(1u)), vec4<u32>(0xffffffffu), b == vec4<u32>());
}

fn shifted(a: vec4<u32>, b: vec4<u32>) -> vec4<u32> {
    return bitcast<vec4<u32>>(bitcast<vec4<i32>>(a) >> (b & vec4<u32>(31u)));
}

// math::exp2 と同じ級数と、同じ順の掛け算。
fn exponent_one(word: u32) -> u32 {
    if (word & 0x7fffffffu) > 0x7f800000u {
        return word;
    }
    let value = bitcast<f32>(word);
    if value >= 128.0 {
        return 0x7f800000u;
    }
    if value < -127.0 {
        return 0u;
    }
    let whole = floor(value + 0.5);
    let rest = (value - whole) * 0.69314718055994530942;
    var sum = 1.0 / 5040.0;
    sum = sum * rest + 1.0 / 720.0;
    sum = sum * rest + 1.0 / 120.0;
    sum = sum * rest + 1.0 / 24.0;
    sum = sum * rest + 1.0 / 6.0;
    sum = sum * rest + 1.0 / 2.0;
    sum = sum * rest + 1.0;
    sum = sum * rest + 1.0;
    let power = i32(whole);
    let half = power >> 1u;
    sum = sum * bitcast<f32>(u32(abs(half + 127)) << 23u);
    sum = sum * bitcast<f32>(u32(abs(power - half + 127)) << 23u);
    return bitcast<u32>(sum);
}

fn exponent(a: vec4<u32>) -> vec4<u32> {
    let value = flush(a);
    return flush(vec4<u32>(exponent_one(value.x), exponent_one(value.y), exponent_one(value.z), exponent_one(value.w)));
}

// wave::sine_cosine と同じ表と、同じ順の計算。
const SINES = array<u32, 32>(
    0x00000000u, 0x3e47c5c2u, 0x3ec3ef16u, 0x3f0e39dau, 0x3f3504f3u, 0x3f54db32u, 0x3f6c835eu, 0x3f7b14bfu,
    0x3f800000u, 0x3f7b14beu, 0x3f6c835eu, 0x3f54db30u, 0x3f3504f3u, 0x3f0e39d9u, 0x3ec3ef10u, 0x3e47c5c1u,
    0xb3bbbd2eu, 0xbe47c5cdu, 0xbec3ef15u, 0xbf0e39dbu, 0xbf3504f5u, 0xbf54db34u, 0xbf6c8361u, 0xbf7b14beu,
    0xbf800000u, 0xbf7b14beu, 0xbf6c835du, 0xbf54db2fu, 0xbf3504efu, 0xbf0e39dbu, 0xbec3ef15u, 0xbe47c5bcu,
);

const COSINES = array<u32, 32>(
    0x3f800000u, 0x3f7b14beu, 0x3f6c835eu, 0x3f54db31u, 0x3f3504f3u, 0x3f0e39d9u, 0x3ec3ef15u, 0x3e47c5bcu,
    0xb33bbd2eu, 0xbe47c5c2u, 0xbec3ef18u, 0xbf0e39dcu, 0xbf3504f3u, 0xbf54db32u, 0xbf6c8360u, 0xbf7b14bfu,
    0xbf800000u, 0xbf7b14beu, 0xbf6c835eu, 0xbf54db30u, 0xbf3504f1u, 0xbf0e39d6u, 0xbec3ef0bu, 0xbe47c5c6u,
    0x324cde2eu, 0x3e47c5c8u, 0x3ec3ef1bu, 0x3f0e39ddu, 0x3f3504f7u, 0x3f54db31u, 0x3f6c835fu, 0x3f7b14bfu,
);

fn kept_real(value: f32) -> f32 {
    return bitcast<f32>(flush(vec4<u32>(bitcast<u32>(value))).x);
}

fn wave_one(word: u32) -> vec2<u32> {
    if (word & 0x7fffffffu) > 0x7f800000u {
        return vec2<u32>(word | 0x00400000u);
    }
    if (word & 0x7fffffffu) == 0x7f800000u {
        return vec2<u32>(0xffc00000u);
    }
    let value = kept_real(bitcast<f32>(word));
    let turns = kept_real(value * bitcast<f32>(0x3e22f983u));
    let point = kept_real(turns - floor(turns)) * 32.0;
    let whole = floor(point);
    let rest = kept_real((point - whole) * bitcast<f32>(0x3e490fdbu));
    let square = kept_real(rest * rest);
    let sine = kept_real(rest - kept_real(kept_real(square * rest) / 6.0));
    let cosine = kept_real(1.0 + kept_real(square * kept_real(-0.5 + kept_real(square * (1.0 / 24.0)))));
    let at = u32(whole) & 31u;
    let ahead = bitcast<f32>(SINES[at]);
    let across = bitcast<f32>(COSINES[at]);
    var made = bitcast<u32>(kept_real(kept_real(ahead * cosine) + kept_real(across * sine)));
    let other = bitcast<u32>(kept_real(kept_real(across * cosine) - kept_real(ahead * sine)));
    if (word & 0x7f800000u) == 0u {
        made = word & 0x80000000u;
    }
    return vec2<u32>(made, other);
}

fn sine(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(wave_one(a.x).x, wave_one(a.y).x, wave_one(a.z).x, wave_one(a.w).x);
}

fn cosine(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(wave_one(a.x).y, wave_one(a.y).y, wave_one(a.z).y, wave_one(a.w).y);
}

// 64 ビットの数は vec2<u32>(上の語, 下の語) で表す。
fn product(a: u32, b: u32) -> vec2<u32> {
    let a0 = a & 0xffffu;
    let a1 = a >> 16u;
    let b0 = b & 0xffffu;
    let b1 = b >> 16u;
    let low = a0 * b0;
    let first = a1 * b0 + (low >> 16u);
    let second = a0 * b1 + (first & 0xffffu);
    return vec2<u32>(a1 * b1 + (first >> 16u) + (second >> 16u), (second << 16u) | (low & 0xffffu));
}

fn add_wide(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let low = a.y + b.y;
    return vec2<u32>(a.x + b.x + u32(low < a.y), low);
}

fn subtract_wide(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    return vec2<u32>(a.x - b.x - u32(a.y < b.y), a.y - b.y);
}

// 128 ビットの積の上の 64 ビット。
fn high_product(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let low = product(a.y, b.y);
    let first = product(a.x, b.y);
    let second = product(a.y, b.x);
    let middle = add_wide(add_wide(vec2<u32>(0u, low.x), vec2<u32>(0u, first.y)), vec2<u32>(0u, second.y));
    return add_wide(add_wide(add_wide(product(a.x, b.x), vec2<u32>(0u, first.x)), vec2<u32>(0u, second.x)), vec2<u32>(0u, middle.x));
}

// `by` は 0 から 63。
fn left_wide(a: vec2<u32>, by: u32) -> vec2<u32> {
    if by == 0u {
        return a;
    }
    if by >= 32u {
        return vec2<u32>(a.y << (by - 32u), 0u);
    }
    return vec2<u32>((a.x << by) | (a.y >> (32u - by)), a.y << by);
}

fn right_wide(a: vec2<u32>, by: u32) -> vec2<u32> {
    if by == 0u {
        return a;
    }
    if by >= 64u {
        return vec2<u32>();
    }
    if by >= 32u {
        return vec2<u32>(0u, a.x >> (by - 32u));
    }
    return vec2<u32>(a.x >> by, (a.y >> by) | (a.x << (32u - by)));
}

fn leading_zeros_wide(a: vec2<u32>) -> u32 {
    if a.x != 0u {
        return countLeadingZeros(a.x);
    }
    return 32u + countLeadingZeros(a.y);
}

// `value` * 2^`scale` に一番近い単精度の数の語。`value` は 0 でない。
fn narrowed(sign_bit: u32, value: vec2<u32>, scale: i32) -> u32 {
    let zeros = leading_zeros_wide(value);
    let normal = left_wide(value, zeros);
    let kept_bits = normal.x >> 8u;
    let rest = normal.x & 0xffu;
    let up = rest > 0x80u || (rest == 0x80u && (normal.y != 0u || (kept_bits & 1u) == 1u));
    let power = u32(scale + 63 - i32(zeros) + 126);
    return sign_bit | ((power << 23u) + kept_bits + u32(up));
}

// 2 を底とする対数。正の正規の数の語を受ける。CPU の math::log2 と同じく、仮数を 1 を挟む範囲へ移し、
// 奇数の冪の級数を整数の固定小数点で求める。
fn log_of_normal(word: u32) -> u32 {
    var power = i32(word >> 23u) - 127;
    let mantissa = (word & 0x007fffffu) | 0x00800000u;
    var one = 0x00800000u;
    if mantissa > 11863283u {
        power += 1;
        one = 0x01000000u;
    }
    let below = mantissa < one;
    let top = select(mantissa - one, one - mantissa, below);
    let bottom = mantissa + one;
    if top == 0u {
        if power == 0 {
            return 0u;
        }
        return bitcast<u32>(f32(power));
    }
    // share = top / bottom を、最上位のビットが立つ 64 ビットの商と 2 の冪で表す。
    var rest = top;
    var shift = 0u;
    while rest < bottom {
        rest <<= 1u;
        shift += 1u;
    }
    rest -= bottom;
    var quotient = vec2<u32>(0u, 1u);
    for (var digit = 0u; digit < 63u; digit++) {
        rest <<= 1u;
        quotient = left_wide(quotient, 1u);
        if rest >= bottom {
            rest -= bottom;
            quotient.y |= 1u;
        }
    }
    // share = quotient * 2^-(63 + shift)。square は share の二乗の 2^64 倍。
    let square = right_wide(high_product(quotient, quotient), 2u * shift - 2u);
    var sum = vec2<u32>(0x030c30c3u, 0x0c30c30cu);
    sum = add_wide(high_product(sum, square), vec2<u32>(0x035e50d7u, 0x9435e50du));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x03c3c3c3u, 0xc3c3c3c3u));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x04444444u, 0x44444444u));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x04ec4ec4u, 0xec4ec4ecu));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x05d1745du, 0x1745d174u));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x071c71c7u, 0x1c71c71cu));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x09249249u, 0x24924924u));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x0cccccccu, 0xccccccccu));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x15555555u, 0x55555555u));
    sum = add_wide(high_product(sum, square), vec2<u32>(0x40000000u, 0x00000000u));
    // share * sum * 2/ln2 = scaled * 2^(-(63 + shift) + 4)。
    let scaled = high_product(high_product(quotient, sum), vec2<u32>(0xb8aa3b29u, 0x5c17f0bbu));
    let sign_bit = select(0u, 0x80000000u, below);
    if power == 0 {
        return narrowed(sign_bit, scaled, -59 - i32(shift));
    }
    // 2^56 を 1 とする固定小数点で整数の部分を足す。
    let part = right_wide(scaled, shift + 3u);
    let whole = vec2<u32>(u32(abs(power)) << 24u, 0u);
    let negative = power < 0;
    let same = negative == below;
    var made = subtract_wide(whole, part);
    if same {
        made = add_wide(whole, part);
    }
    return narrowed(select(0u, 0x80000000u, negative), made, -56);
}

fn logarithm_one(word: u32) -> u32 {
    let size = word & 0x7fffffffu;
    if size == 0u {
        return 0xff800000u;
    }
    if size > 0x7f800000u || word >= 0x80000000u {
        return 0xffffffffu;
    }
    if word == 0x7f800000u {
        return word;
    }
    return log_of_normal(word);
}

fn logarithm(a: vec4<u32>) -> vec4<u32> {
    let value = flush(a);
    return flush(vec4<u32>(logarithm_one(value.x), logarithm_one(value.y), logarithm_one(value.z), logarithm_one(value.w)));
}

fn root_one(word: u32) -> u32 {
    let size = word & 0x7fffffffu;
    if size == 0u || word == 0x7f800000u {
        return word;
    }
    if size > 0x7f800000u || word >= 0x80000000u {
        return 0x7fc00000u;
    }
    return bitcast<u32>(sqrt(bitcast<f32>(word)));
}

fn root(a: vec4<u32>) -> vec4<u32> {
    let value = flush(a);
    return flush(vec4<u32>(root_one(value.x), root_one(value.y), root_one(value.z), root_one(value.w)));
}

fn inverse_root(a: vec4<u32>) -> vec4<u32> {
    let value = flush(a);
    let made = vec4<u32>(root_one(value.x), root_one(value.y), root_one(value.z), root_one(value.w));
    return divided(vec4<u32>(0x3f800000u), made);
}

// 組の四つの並びは左上・右上・左下・右下。差は左上から取り、組の全てに同じ値。
fn slope_across(a: vec4<u32>) -> vec4<u32> {
    return added(a.yyyy, a.xxxx ^ vec4<u32>(0x80000000u));
}

fn slope_down(a: vec4<u32>) -> vec4<u32> {
    return added(a.zzzz, a.xxxx ^ vec4<u32>(0x80000000u));
}

fn reciprocal_of(a: vec4<u32>) -> vec4<u32> {
    return divided(vec4<u32>(0x3f800000u), a);
}

fn to_half_one(word: u32) -> u32 {
    let sign = (word >> 16u) & 0x8000u;
    let size = word & 0x7fffffffu;
    if (size > 0x7f800000u) {
        return sign | 0x7fffu;
    }
    if (size == 0x7f800000u) {
        return sign | 0x7c00u;
    }
    if (size >= 0x47800000u) {
        return sign | 0x7bffu;
    }
    if (size >= 0x38800000u) {
        return sign | ((size >> 13u) - (112u << 10u));
    }
    if (size >= 0x33800000u) {
        return sign | (((size & 0x007fffffu) | 0x00800000u) >> (126u - (size >> 23u)));
    }
    return sign;
}

fn to_half(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(to_half_one(a.x), to_half_one(a.y), to_half_one(a.z), to_half_one(a.w));
}

fn from_half_one(word: u32) -> u32 {
    let sign = (word & 0x8000u) << 16u;
    let power = (word >> 10u) & 31u;
    let rest = word & 0x3ffu;
    if (power == 31u) {
        return sign | 0x7f800000u | (rest << 13u);
    }
    if (power != 0u) {
        return sign | ((power + 112u) << 23u) | (rest << 13u);
    }
    if (rest == 0u) {
        return sign;
    }
    // 非正規化数は一番上の 1 を暗黙の位置へ寄せる。
    let top = firstLeadingBit(rest);
    return sign | ((top + 103u) << 23u) | ((rest << (23u - top)) & 0x007fffffu);
}

fn from_half(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(from_half_one(a.x), from_half_one(a.y), from_half_one(a.z), from_half_one(a.w));
}

fn first_high(a: vec4<u32>) -> vec4<u32> {
    return select(31u - firstLeadingBit(a), vec4<u32>(0xffffffffu), a == vec4<u32>(0u));
}

fn first_high_signed(a: vec4<u32>) -> vec4<u32> {
    return first_high(select(a, ~a, (a & vec4<u32>(0x80000000u)) != vec4<u32>(0u)));
}

fn slope_across_fine(a: vec4<u32>) -> vec4<u32> {
    return added(a.yyww, a.xxzz ^ vec4<u32>(0x80000000u));
}

fn slope_down_fine(a: vec4<u32>) -> vec4<u32> {
    return added(a.zwzw, a.xyxy ^ vec4<u32>(0x80000000u));
}

fn fraction(a: vec4<u32>) -> vec4<u32> {
    let value = real(a);
    return stored_word(value - floor(value));
}

fn nearest(a: vec4<u32>) -> vec4<u32> {
    return stored_word(round(real(a)));
}

fn floored(a: vec4<u32>) -> vec4<u32> {
    return stored_word(floor(real(a)));
}

fn ceiled(a: vec4<u32>) -> vec4<u32> {
    return stored_word(ceil(real(a)));
}

fn truncated(a: vec4<u32>) -> vec4<u32> {
    return stored_word(trunc(real(a)));
}

fn to_int_one(word: u32) -> u32 {
    let size = word & 0x7fffffffu;
    if size > 0x7f800000u {
        return 0u;
    }
    if size >= 0x4f000000u {
        return select(0x7fffffffu, 0x80000000u, word >= 0x80000000u);
    }
    return bitcast<u32>(i32(bitcast<f32>(word)));
}

fn to_int(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(to_int_one(a.x), to_int_one(a.y), to_int_one(a.z), to_int_one(a.w));
}

fn to_uint_one(word: u32) -> u32 {
    if word > 0x7f800000u {
        return 0u;
    }
    if word >= 0x4f800000u {
        return 0xffffffffu;
    }
    return u32(bitcast<f32>(word));
}

fn to_uint(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(to_uint_one(a.x), to_uint_one(a.y), to_uint_one(a.z), to_uint_one(a.w));
}

// 整数に一番近い単精度の数 (半分は偶数)。GPU の変換は丸めの向きが決まっていないので、整数で求める。
fn from_uint_one(value: u32) -> u32 {
    if value == 0u {
        return 0u;
    }
    let zeros = countLeadingZeros(value);
    let normal = value << zeros;
    let kept_bits = normal >> 8u;
    let rest = normal & 0xffu;
    let up = rest > 0x80u || (rest == 0x80u && (kept_bits & 1u) == 1u);
    return ((157u - zeros) << 23u) + kept_bits + u32(up);
}

fn from_int_one(value: u32) -> u32 {
    if value >= 0x80000000u {
        return from_uint_one(0u - value) | 0x80000000u;
    }
    return from_uint_one(value);
}

fn from_int(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(from_int_one(a.x), from_int_one(a.y), from_int_one(a.z), from_int_one(a.w));
}

fn from_uint(a: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(from_uint_one(a.x), from_uint_one(a.y), from_uint_one(a.z), from_uint_one(a.w));
}
