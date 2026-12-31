// math::level と同じ。`square` は長さの二乗の語で、答えは段の語。
fn level_of(square: u32) -> u32 {
    let size = square & 0x7fffffffu;
    if size > 0x7f800000u || square == 0x7f800000u {
        return 0x7f7fffffu;
    }
    if square >= 0x80000000u || size < 0x00800000u {
        return 0xff7fffffu;
    }
    let power = i32(square >> 23u) - 127;
    let mantissa = (square & 0x007fffffu) | 0x00800000u;
    let top = mantissa - 0x00800000u;
    let bottom = mantissa + 0x00800000u;
    var rest = top;
    var quotient = vec2<u32>();
    for (var digit = 0u; digit < 64u; digit++) {
        rest <<= 1u;
        quotient = left_wide(quotient, 1u);
        if rest >= bottom {
            rest -= bottom;
            quotient.y |= 1u;
        }
    }
    let squared = high_product(quotient, quotient);
    let third = high_product(squared, vec2<u32>(0x55555555u, 0x55555555u));
    let factor = add_wide(vec2<u32>(0x40000000u, 0u), right_wide(third, 2u));
    let scaled = high_product(high_product(quotient, factor), vec2<u32>(0xb8aa3b29u, 0x5c17f0bbu));
    // 2^56 を 1 とする固定小数点で整数の部分を足し、128 倍して半分を足し、床を取る。
    let whole = add_wide(vec2<u32>(bitcast<u32>(power) << 24u, 0u), right_wide(scaled, 4u));
    let rounded = add_wide(whole, vec2<u32>(0x00010000u, 0u));
    // 指数が 127 のときは 2^63 を超えるので、0 以上の指数では符号の無い数として右へずらす。
    var steps = bitcast<i32>(rounded.x) >> 17u;
    if power >= 0 {
        steps = i32(rounded.x >> 17u);
    }
    return bitcast<u32>(f32(steps) / 256.0);
}
