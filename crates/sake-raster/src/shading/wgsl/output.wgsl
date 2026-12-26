// `output.rs` の、深さとステンシルの試しと、描く先への混ぜと同じ計算。状態の語の並べ方は `merging.rs`。

// 0 以上の 64 ビットの数の下の `drop` ビット (0 から 63) を落とし、最も近い整数にする。真ん中は偶数へ。
fn rounded_wide(value: vec2<u32>, drop_bits: u32) -> vec2<u32> {
    let whole = right_wide(value, drop_bits);
    if drop_bits == 0u {
        return whole;
    }
    let low = subtract_wide(value, left_wide(whole, drop_bits));
    let half_value = left_wide(vec2<u32>(0u, 1u), drop_bits - 1u);
    let above = low.x > half_value.x || (low.x == half_value.x && low.y > half_value.y);
    let same = low.x == half_value.x && low.y == half_value.y;
    if above || (same && (whole.y & 1u) == 1u) {
        return add_wide(whole, vec2<u32>(0u, 1u));
    }
    return whole;
}

// 0 から 1 の値の語を 0 から `most` の整数にする (`texel::encode::unorm` の偶数への丸め)。
fn unorm_word(bits: u32, most: u32) -> u32 {
    if (bits & 0x80000000u) != 0u || bits > 0x7f800000u {
        return 0u;
    }
    if bits >= 0x3f800000u {
        return most;
    }
    var fraction_bits = bits & 0x7fffffu;
    let exponent_bits = (bits >> 23u) & 0xffu;
    var power = 149u;
    if exponent_bits != 0u {
        fraction_bits |= 0x800000u;
        power = 150u - exponent_bits;
    }
    if power >= 63u {
        return 0u;
    }
    let made = product(fraction_bits, most);
    if (made.x | made.y) == 0u {
        return 0u;
    }
    let length_bits = 64u - leading_zeros_wide(made);
    var extra = 0u;
    if length_bits > 24u {
        extra = length_bits - 24u;
    }
    return rounded_wide(rounded_wide(made, extra), power - extra).y;
}

fn byte_word(bits: u32) -> u32 {
    return unorm_word(bits, 255u);
}

// 値の語を半精度の語にする (`texel::encode::drawn_half`)。
fn drawn_half_word(bits: u32) -> u32 {
    let sign_bit = (bits & 0x80000000u) >> 16u;
    let size = bits & 0x7fffffffu;
    if size > 0x7f800000u {
        return sign_bit | 0x7fffu;
    }
    if size == 0x7f800000u {
        return sign_bit | 0x7c00u;
    }
    if size >= 0x47800000u {
        return sign_bit | 0x7bffu;
    }
    if size >= 0x38800000u {
        return sign_bit | ((size - 0x38000000u) >> 13u);
    }
    let shift = 126u - (size >> 23u);
    if shift < 32u {
        return sign_bit | (((size & 0x7fffffu) | 0x800000u) >> shift);
    }
    return sign_bit;
}

// 数の大小を、整数の大小にする。数でない値は呼ぶ側が除く。
fn float_key(word: u32) -> u32 {
    let size = word & 0x7fffffffu;
    if (word & 0x80000000u) != 0u {
        return 0x80000000u - size;
    }
    return 0x80000000u + size;
}

// 比べ方 (D3D11_COMPARISON_FUNC) の番号 `compare` の真偽。三つは新しい値と在る値の関係。
fn holds(compare: u32, lower: bool, same: bool, higher: bool) -> bool {
    switch compare {
        case 2u: { return lower; }
        case 3u: { return same; }
        case 4u: { return lower || same; }
        case 5u: { return higher; }
        case 6u: { return !same; }
        case 7u: { return higher || same; }
        case 8u: { return true; }
        default: { return false; }
    }
}

fn holds_words(compare: u32, new_word: u32, old_word: u32) -> bool {
    let a = float_key(new_word);
    let b = float_key(old_word);
    let known = (new_word & 0x7fffffffu) <= 0x7f800000u && (old_word & 0x7fffffffu) <= 0x7f800000u;
    return holds(compare, known && (a < b), known && (a == b), known && (a > b));
}

fn holds_whole(compare: u32, new_value: u32, old_value: u32) -> bool {
    return holds(compare, (new_value < old_value), new_value == old_value, (new_value > old_value));
}

// ステンシルの書き方 (D3D11_STENCIL_OP) の番号 `keep` の値。
fn applied(keep: u32, old_value: u32, reference: u32) -> u32 {
    switch keep {
        case 2u: { return 0u; }
        case 3u: { return reference; }
        case 4u: { return min(old_value + 1u, 255u); }
        case 5u: { return max(old_value, 1u) - 1u; }
        case 6u: { return old_value ^ 255u; }
        case 7u: { return (old_value + 1u) & 255u; }
        case 8u: { return (old_value + 255u) & 255u; }
        default: { return old_value; }
    }
}

struct Tested {
    drawn: bool,
    pixel: vec2<u32>,
}

// 単精度の深さと 8 ビットのステンシルの画素 (`Test::single`)。
// `test` は深さ (比べ方 | 書くか << 4、試さなければ 0)、ステンシル (有無 | 読む << 8 | 書く << 16 | 基準 << 24)、表、裏。
fn tested_single(test: vec4<u32>, depth_word: u32, front: bool, pixel: vec2<u32>) -> Tested {
    let compare = test.x & 15u;
    let near = compare == 0u || holds_words(compare, depth_word, pixel.x);
    let stencil = pixel.y & 255u;
    var seen = true;
    var made = stencil;
    if (test.y & 1u) != 0u {
        let read = (test.y >> 8u) & 255u;
        let write = (test.y >> 16u) & 255u;
        let reference = test.y >> 24u;
        var side = test.w;
        if front {
            side = test.z;
        }
        seen = holds_whole(side >> 12u, reference & read, stencil & read);
        var act = side & 15u;
        if seen && !near {
            act = (side >> 4u) & 15u;
        }
        if seen && near {
            act = (side >> 8u) & 15u;
        }
        made = (applied(act, stencil, reference) & write) | (stencil & (write ^ 255u));
    }
    let drawn = seen && near;
    var kept_word = pixel.x;
    if drawn && compare != 0u && (test.x & 16u) != 0u {
        kept_word = depth_word;
    }
    return Tested(drawn, vec2<u32>(kept_word, (pixel.y & 0xffffff00u) | made));
}

// 16 ビットの深さの画素 (`Test::short`)。`pixel.x` の下の 16 ビットが画素。
fn tested_short(test: vec4<u32>, depth_word: u32, pixel: vec2<u32>) -> Tested {
    let compare = test.x & 15u;
    let new_value = unorm_word(depth_word, 0xffffu);
    let drawn = compare == 0u || holds_whole(compare, new_value, pixel.x);
    var kept_word = pixel.x;
    if drawn && compare != 0u && (test.x & 16u) != 0u {
        kept_word = new_value;
    }
    return Tested(drawn, vec2<u32>(kept_word, pixel.y));
}

// n / 255 に一番近い単精度の数の語。2 進で n の 8 ビットが繰り返すので、上の 24 桁を取って次の桁で丸める。
fn share_word(part: u32) -> u32 {
    if part == 0u {
        return 0u;
    }
    if part >= 255u {
        return 0x3f800000u;
    }
    let repeated = part * 0x01010101u;
    let zeros = countLeadingZeros(repeated);
    let normal = left_wide(vec2<u32>(repeated, repeated), zeros).x;
    return ((126u - zeros) << 23u) + (((normal >> 8u) & 0x7fffffu) + ((normal >> 7u) & 1u));
}

// 前の計算とまとめさせない (積と和を一つの丸めにされると、CPU と下の桁が変わる)。
fn alone_word(value: f32, zero: u32) -> f32 {
    return bitcast<f32>(bitcast<u32>(value) ^ zero);
}

// 係数の番号は下の 4 ビットが種類 (0 の係数から順に 8 種類)、16 が 1 からの残り。
fn weight_rest(weight: u32) -> bool {
    return (weight & 16u) != 0u;
}

// 要素 `part` の、アルファの要素での係数 (`Weight::share`)。
fn share_of(weight: u32, part: u32, source: vec4<f32>, under: vec4<f32>, given: vec4<f32>) -> f32 {
    var value = 0.0;
    switch weight & 15u {
        case 0u: { return 0.0; }
        case 1u: { return 1.0; }
        case 2u: { value = source[part]; }
        case 3u: { value = source.w; }
        case 4u: { value = under.w; }
        case 5u: { value = under[part]; }
        case 6u: {
            if part == 3u {
                return 1.0;
            }
            return min(source.w, 1.0 - under.w);
        }
        default: { value = given[part]; }
    }
    if weight_rest(weight) {
        return 1.0 - value;
    }
    return value;
}

// 8 ビットの値に係数を掛けたもの (値の 1 が 256) (`Weight::times`)。
fn times(weight: u32, value: u32, part: u32, source: vec4<u32>, under: vec4<u32>, given: vec4<u32>) -> u32 {
    var share = 0u;
    switch weight & 15u {
        case 0u: { return 0u; }
        case 1u: { return value << 8u; }
        case 2u: { share = source[part]; }
        case 3u: { share = source.w; }
        case 4u: { share = under.w; }
        case 5u: { share = under[part]; }
        case 6u: {
            if part == 3u {
                return value << 8u;
            }
            share = min(source.w, under.w ^ 255u);
        }
        default: { share = given[part]; }
    }
    if weight_rest(weight) && (weight & 15u) != 6u {
        share ^= 255u;
    }
    let made = (value * share) & 0xffffu;
    return (made + (made >> 8u)) & 0xffffu;
}

fn nearest_part(value: u32) -> u32 {
    return min(value + 128u, 0xffffu) >> 8u;
}

// アルファの要素での係数。色の係数はアルファの係数にする (`Weight::alone`)。
fn lone(weight: u32) -> u32 {
    switch weight & 15u {
        case 2u: { return 3u | (weight & 16u); }
        case 5u: { return 4u | (weight & 16u); }
        default: { return weight; }
    }
}

// 色とアルファが一つの式で、飽和の係数が無いか (`Mix::even`)。
fn even_mix(color: u32, alpha: u32) -> bool {
    let source = color & 255u;
    let target_weight = (color >> 8u) & 255u;
    let same = (color >> 16u) == (alpha >> 16u) && lone(source) == lone(alpha & 255u) && lone(target_weight) == lone((alpha >> 8u) & 255u);
    return same && (source & 15u) != 6u && (target_weight & 15u) != 6u;
}

// 元の色の語 `source` を、赤・緑・青・アルファの順の 8 ビットの画素 `under` に混ぜる (`Merge::bytes`)。
// `merge` は色の混ぜ方と アルファの混ぜ方 (元の係数 | 先の係数 << 8 | 演算 << 16)、混ぜるか | 書く要素 << 1、0 (実行時の値)。
fn merged_bytes(merge: vec4<u32>, factor: vec4<u32>, source: vec4<u32>, under: vec4<u32>) -> vec4<u32> {
    let color = merge.x;
    let alpha = merge.y;
    let zero = merge.w;
    let bytes = vec4<u32>(byte_word(source.x), byte_word(source.y), byte_word(source.z), byte_word(source.w));
    var made = bytes;
    if (merge.z & 1u) != 0u && !even_mix(color, alpha) {
        // 0 と 1 の間に収めた単精度の色で混ぜる。
        var held = vec4<f32>();
        var old = vec4<f32>();
        var given = vec4<f32>();
        for (var part = 0u; part < 4u; part++) {
            let word = source[part];
            var inside = 0u;
            if (word & 0x80000000u) == 0u && word <= 0x7f800000u {
                inside = min(word, 0x3f800000u);
            }
            held[part] = bitcast<f32>(inside);
            old[part] = bitcast<f32>(share_word(under[part]));
            given[part] = bitcast<f32>(factor[part]);
        }
        for (var part = 0u; part < 4u; part++) {
            var mix_word = color;
            if part == 3u {
                mix_word = alpha;
            }
            let fresh = alone_word(held[part] * share_of(mix_word & 255u, part, held, old, given), zero);
            let stays = alone_word(old[part] * share_of((mix_word >> 8u) & 255u, part, held, old, given), zero);
            var value = 0.0;
            switch mix_word >> 16u {
                case 1u: { value = fresh + stays; }
                case 2u: { value = fresh - stays; }
                case 3u: { value = stays - fresh; }
                case 4u: { value = min(held[part], old[part]); }
                default: { value = max(held[part], old[part]); }
            }
            made[part] = byte_word(bitcast<u32>(value));
        }
    } else if (merge.z & 1u) != 0u {
        let given = vec4<u32>(byte_word(factor.x), byte_word(factor.y), byte_word(factor.z), byte_word(factor.w));
        for (var part = 0u; part < 4u; part++) {
            var mix_word = color;
            if part == 3u {
                mix_word = alpha;
            }
            let fresh = times(mix_word & 255u, made[part], part, bytes, under, given);
            let stays = times((mix_word >> 8u) & 255u, under[part], part, bytes, under, given);
            switch mix_word >> 16u {
                case 1u: { made[part] = nearest_part(min(fresh + stays, 0xffffu)); }
                case 2u: { made[part] = nearest_part(max(fresh, stays) - stays); }
                case 3u: { made[part] = nearest_part(max(stays, fresh) - fresh); }
                case 4u: { made[part] = min(under[part], made[part]); }
                default: { made[part] = max(under[part], made[part]); }
            }
        }
    }
    for (var part = 0u; part < 4u; part++) {
        if (merge.z & (2u << part)) == 0u {
            made[part] = under[part];
        }
    }
    return made;
}
