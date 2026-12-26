alias Reg = array<vec4<u32>, 4>;

var<private> depth: vec4<u32>;
var<private> kept: vec4<u32>;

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
    return bitcast<u32>(log2(bitcast<f32>(word)));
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

fn from_int(a: vec4<u32>) -> vec4<u32> {
    return bitcast<vec4<u32>>(vec4<f32>(bitcast<vec4<i32>>(a)));
}

fn from_uint(a: vec4<u32>) -> vec4<u32> {
    return bitcast<vec4<u32>>(vec4<f32>(a));
}
