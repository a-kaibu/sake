// 一つの描く命令を、2×2 の画素の組ごとに進める入口の共通の部分。命令ごとの値の読み書きは `draw.rs` が後に足す。
//
// `frame` の並びは `draw.rs` と同じ。色の面は一画素が 1・2・4 語、深さの面は単精度の形が 2 語、16 ビットの形が 1 語。

@group(3) @binding(0) var<storage, read> frame: array<u32>;
@group(3) @binding(1) var<storage, read_write> color_words: array<u32>;
@group(3) @binding(2) var<storage, read_write> deep_words: array<u32>;

fn merge_words() -> vec4<u32> {
    return vec4<u32>(frame[5], frame[6], frame[7], frame[0]);
}

fn factor_words() -> vec4<u32> {
    return vec4<u32>(frame[9], frame[10], frame[11], frame[12]);
}

fn test_words() -> vec4<u32> {
    return vec4<u32>(frame[13], frame[14], frame[15], frame[16]);
}

// 画素の組の四つの並びの、面の位置。
fn lane_x(origin: vec2<u32>) -> vec4<u32> {
    return vec4<u32>(origin.x, origin.x + 1u, origin.x, origin.x + 1u);
}

fn lane_y(origin: vec2<u32>) -> vec4<u32> {
    return vec4<u32>(origin.y, origin.y, origin.y + 1u, origin.y + 1u);
}

// 三角形の覆う並び。行ごとの列の範囲は CPU が求めて置く。
fn covered(face: u32, x: vec4<u32>, y: vec4<u32>) -> vec4<u32> {
    let first = frame[face + 8u];
    let count = frame[face + 9u];
    let base = frame[face + 10u];
    var made = vec4<u32>();
    for (var lane = 0u; lane < 4u; lane++) {
        if y[lane] >= first && y[lane] - first < count {
            let span = frame[base + y[lane] - first];
            if x[lane] >= (span & 0xffffu) && x[lane] < (span >> 16u) {
                made[lane] = 0xffffffffu;
            }
        }
    }
    return made;
}

// 平面の位置の値 (`Plane::at`)。掛けた値と足した値を、順のまま丸める。
fn plane_at(at: u32, x: u32, y: u32) -> u32 {
    let zero = frame[0];
    let constant = bitcast<f32>(frame[at]);
    let across = bitcast<f32>(frame[at + 1u]);
    let down = bitcast<f32>(frame[at + 2u]);
    let lower = alone_word((f32(y) + 0.5) * down, zero);
    let first = alone_word(constant + lower, zero);
    let right = alone_word((f32(x) + 0.5) * across, zero);
    return bitcast<u32>(first + right);
}

// 1 / x の語。GPU の割り算は下の桁が定まらないので、仮数を整数で割って丸める。
fn reciprocal_word(word: u32) -> u32 {
    let sign_bit = word & 0x80000000u;
    let size = word & 0x7fffffffu;
    if size > 0x7f800000u {
        return 0x7fc00000u;
    }
    if size == 0u {
        return sign_bit | 0x7f800000u;
    }
    if size == 0x7f800000u {
        return sign_bit;
    }
    var power = i32(size >> 23u);
    var mantissa = (size & 0x7fffffu) | 0x800000u;
    if power == 0 {
        let shift = countLeadingZeros(size) - 8u;
        mantissa = size << shift;
        power = 1 - i32(shift);
    }
    if mantissa == 0x800000u {
        let made = 254 - power;
        if made >= 255 {
            return sign_bit | 0x7f800000u;
        }
        if made <= 0 {
            return sign_bit | (0x400000u >> u32(-made));
        }
        return sign_bit | (u32(made) << 23u);
    }
    // 2^47 / mantissa の商と余り。
    var quotient = 0u;
    var rest = 1u;
    for (var turn = 0u; turn < 47u; turn++) {
        rest <<= 1u;
        quotient <<= 1u;
        if rest >= mantissa {
            rest -= mantissa;
            quotient |= 1u;
        }
    }
    let made = 253 - power;
    if made >= 255 {
        return sign_bit | 0x7f800000u;
    }
    if made > 0 {
        return sign_bit | ((u32(made - 1) << 23u) + quotient + u32(rest * 2u > mantissa));
    }
    // 正規の数より小さい答え。
    let drop_bits = u32(1 - made);
    if drop_bits > 24u {
        return sign_bit;
    }
    let kept_bits = quotient >> drop_bits;
    let low = quotient & ((1u << drop_bits) - 1u);
    let half_value = 1u << (drop_bits - 1u);
    let up = low > half_value || (low == half_value && (rest != 0u || (kept_bits & 1u) == 1u));
    return sign_bit | (kept_bits + u32(up));
}

fn reciprocal(words: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(reciprocal_word(words.x), reciprocal_word(words.y), reciprocal_word(words.z), reciprocal_word(words.w));
}

fn plane_lanes(at: u32, x: vec4<u32>, y: vec4<u32>) -> vec4<u32> {
    return vec4<u32>(plane_at(at, x.x, y.x), plane_at(at, x.y, y.y), plane_at(at, x.z, y.z), plane_at(at, x.w, y.w));
}

// 深さを描く範囲の手前と奥の間に収める。数でない値は手前と奥の小さい方。
fn held_depth(word: u32) -> u32 {
    let low = frame[18];
    let high = frame[19];
    if (word & 0x7fffffffu) > 0x7f800000u || float_key(word) < float_key(low) {
        return low;
    }
    if float_key(word) > float_key(high) {
        return high;
    }
    return word;
}

// 深さの試しを通る並びを残し、深さの面を書く。
fn tried_lanes(x: vec4<u32>, y: vec4<u32>, values: vec4<u32>, front: bool, wanted: vec4<u32>) -> vec4<u32> {
    let kind = frame[3];
    var made = wanted;
    if kind == 0u {
        return made;
    }
    let row = frame[4];
    for (var lane = 0u; lane < 4u; lane++) {
        if made[lane] == 0u {
            continue;
        }
        let depth_word = held_depth(values[lane]);
        if kind == 1u {
            let at = y[lane] * row + x[lane] * 2u;
            let result = tested_single(test_words(), depth_word, front, vec2<u32>(deep_words[at], deep_words[at + 1u]));
            deep_words[at] = result.pixel.x;
            deep_words[at + 1u] = result.pixel.y;
            if !result.drawn {
                made[lane] = 0u;
            }
        } else {
            let at = y[lane] * row + x[lane];
            let result = tested_short(test_words(), depth_word, vec2<u32>(deep_words[at], 0u));
            deep_words[at] = result.pixel.x;
            if !result.drawn {
                made[lane] = 0u;
            }
        }
    }
    return made;
}

fn unpacked(word: u32) -> vec4<u32> {
    return vec4<u32>(word & 255u, (word >> 8u) & 255u, (word >> 16u) & 255u, word >> 24u);
}

fn packed(parts: vec4<u32>) -> u32 {
    return parts.x | (parts.y << 8u) | (parts.z << 16u) | (parts.w << 24u);
}

// 真理値表の下の 4 ビットの、ビットごとの演算 (`LogicOp::apply`)。
fn logical(truth: u32, source: u32, under: u32) -> u32 {
    var made = 0u;
    if (truth & 8u) != 0u {
        made |= source & under;
    }
    if (truth & 4u) != 0u {
        made |= source & ~under;
    }
    if (truth & 2u) != 0u {
        made |= ~source & under;
    }
    if (truth & 1u) != 0u {
        made |= ~source & ~under;
    }
    return made & 255u;
}

// 元の色の語を、画素に混ぜて書く (`Merge::pixel`)。
fn write_pixel(x: u32, y: u32, source: vec4<u32>) {
    let row = frame[1];
    let pixels = frame[2];
    let merge = merge_words();
    switch pixels {
        case 0u, 1u: {
            let at = y * row + x;
            var under = unpacked(color_words[at]);
            if pixels == 1u {
                under = under.zyxw;
            }
            var made = merged_bytes(merge, factor_words(), source, under);
            if pixels == 1u {
                made = made.zyxw;
            }
            color_words[at] = packed(made);
        }
        case 2u, 3u: {
            var parts = 4u;
            if pixels == 3u {
                parts = 1u;
            }
            let at = y * row + x * parts;
            for (var part = 0u; part < parts; part++) {
                if (merge.z & (2u << part)) != 0u {
                    color_words[at + part] = source[part];
                }
            }
        }
        case 5u: {
            let at = y * row + x;
            let logic = frame[8];
            var made = unpacked(color_words[at]);
            for (var part = 0u; part < 4u; part++) {
                if (merge.z & (2u << part)) != 0u {
                    if logic == 0u {
                        made[part] = min(source[part], 255u);
                    } else {
                        made[part] = logical(logic, source[part] & 255u, made[part]);
                    }
                }
            }
            color_words[at] = packed(made);
        }
        default: {
            let at = y * row + x * 2u;
            for (var part = 0u; part < 4u; part++) {
                if (merge.z & (2u << part)) != 0u {
                    let word = at + part / 2u;
                    let shift = (part & 1u) * 16u;
                    color_words[word] = (color_words[word] & ~(0xffffu << shift)) | (drawn_half_word(source[part]) << shift);
                }
            }
        }
    }
}
