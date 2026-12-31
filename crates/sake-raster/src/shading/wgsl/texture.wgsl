// texture.rs と同じ標本。テクスチャの中身は `texels`、表と説明は `tables` (並びは texture.rs の `Bindings`)。

@group(2) @binding(0) var<storage, read> texels: array<u32>;
@group(2) @binding(1) var<storage, read> tables: array<u32>;

const UNIT = 0u;
const SHARE = 256u;
const VIEWS = 32897u;
const SAMPLERS = 33025u;

// テクスチャの先頭から `at` バイト目。中身の外は 0。
fn byte_at(start: u32, length: u32, at: u32) -> u32 {
    if at >= length {
        return 0u;
    }
    let place = start + at;
    return (texels[place >> 2u] >> ((place & 3u) * 8u)) & 0xffu;
}

struct Sheet {
    start: u32,
    length: u32,
    offset: u32,
    row: u32,
    width: u32,
    height: u32,
}

// `count` バイトの塊を読む。どれかが中身の外なら全て 0 (CPU の `first_chunk` と同じ)。
fn chunk(sheet: Sheet, at: u32, count: u32) -> vec4<u32> {
    var made = vec4<u32>();
    if at + count > sheet.length || at + count < at {
        return made;
    }
    for (var part = 0u; part < count; part++) {
        made[part] = byte_at(sheet.start, sheet.length, at + part);
    }
    return made;
}

fn place_of(sheet: Sheet, column: u32, row: u32, size: u32) -> u32 {
    return row * sheet.row + column * size + sheet.offset;
}

fn widened(word: u32) -> vec3<u32> {
    let green = (word >> 5u) & 63u;
    let red = (word >> 11u) & 31u;
    let blue = word & 31u;
    return vec3<u32>((red << 3u) | (red >> 2u), (green << 2u) | (green >> 4u), (blue << 3u) | (blue >> 2u));
}

fn mixed_color(index: u32, four: bool, a: u32, b: u32) -> u32 {
    if index == 0u {
        return a;
    }
    if index == 1u {
        return b;
    }
    if four {
        if index == 2u {
            return (a * 171u + b * 85u) >> 8u;
        }
        return (a * 85u + b * 171u) >> 8u;
    }
    if index == 2u {
        return (a + b) >> 1u;
    }
    return 0u;
}

fn mixed_alpha(index: u32, a: u32, b: u32) -> u32 {
    var parts = 5u;
    if a > b {
        parts = 7u;
    }
    if index == 0u {
        return a;
    }
    if index == 1u {
        return b;
    }
    if parts == 5u && index == 6u {
        return 0u;
    }
    if parts == 5u && index == 7u {
        return 255u;
    }
    let far = index - 1u;
    return ((parts - far) * a + far * b + parts / 2u) / parts;
}

// `bytes` の 8 バイト (下位から) を二つの語にする。
fn eight(sheet: Sheet, at: u32) -> vec2<u32> {
    let low = chunk(sheet, at, 4u);
    let high = chunk(sheet, at + 4u, 4u);
    return vec2<u32>(
        low.x | (low.y << 8u) | (low.z << 16u) | (low.w << 24u),
        high.x | (high.y << 8u) | (high.z << 16u) | (high.w << 24u),
    );
}

// 圧縮した塊の中の画素。`kind` は 0 が DXT1、1 が DXT3、2 が DXT5。
fn packed_texel(sheet: Sheet, kind: u32, column: u32, row: u32) -> vec4<u32> {
    var size = 16u;
    if kind == 0u {
        size = 8u;
    }
    let start = (row / 4u) * sheet.row + (column / 4u) * size + sheet.offset;
    if start > sheet.length || sheet.length - start < size {
        return vec4<u32>();
    }
    let at = ((row & 3u) << 2u) | (column & 3u);
    var color_at = start;
    if kind != 0u {
        color_at = start + 8u;
    }
    let colors = eight(sheet, color_at);
    let first = colors.x & 0xffffu;
    let second = colors.x >> 16u;
    let index = (colors.y >> (at * 2u)) & 3u;
    let four = kind != 0u || first > second;
    let near = widened(first);
    let far = widened(second);
    var alpha = 255u;
    if kind == 0u {
        if !four && index == 3u {
            alpha = 0u;
        }
    } else {
        let bits = eight(sheet, start);
        if kind == 1u {
            alpha = (right_wide(vec2<u32>(bits.y, bits.x), at * 4u).y & 15u) * 17u;
        } else {
            // 下の 2 バイトが端の値、その上の 6 バイトが 3 ビットずつの番号。
            let codes = right_wide(vec2<u32>(bits.y >> 16u, (bits.x >> 16u) | (bits.y << 16u)), at * 3u);
            alpha = mixed_alpha(codes.y & 7u, bits.x & 0xffu, (bits.x >> 8u) & 0xffu);
        }
    }
    return vec4<u32>(
        mixed_color(index, four, near.x, far.x),
        mixed_color(index, four, near.y, far.y),
        mixed_color(index, four, near.z, far.z),
        alpha,
    );
}

// 説明の語を読む。
struct View {
    start: u32,
    length: u32,
    format: u32,
    kind: u32,
    count: u32,
    levels: u32,
    depth: u32,
}

struct Picker {
    blends: u32,
    reach: vec3<u32>,
    bias: f32,
    least: f32,
    most: f32,
    border: vec4<u32>,
    edge: vec4<u32>,
}

fn view_at(at: u32) -> View {
    return View(tables[at], tables[at + 1u], tables[at + 2u], tables[at + 3u], tables[at + 4u], at + 6u, tables[at + 5u]);
}

fn picker_at(at: u32) -> Picker {
    let edge = tables[at + 10u];
    return Picker(
        tables[at],
        vec3<u32>(tables[at + 1u], tables[at + 2u], tables[at + 11u]),
        bitcast<f32>(tables[at + 3u]),
        bitcast<f32>(tables[at + 4u]),
        bitcast<f32>(tables[at + 5u]),
        vec4<u32>(tables[at + 6u], tables[at + 7u], tables[at + 8u], tables[at + 9u]),
        vec4<u32>(edge & 0xffu, (edge >> 8u) & 0xffu, (edge >> 16u) & 0xffu, edge >> 24u),
    );
}

fn sheet_of(view: View, level: u32) -> Sheet {
    let at = view.levels + min(level, view.count - 1u) * 4u;
    return Sheet(view.start, view.length, tables[at], tables[at + 1u], tables[at + 2u], tables[at + 3u]);
}

// 外の座標の番号。塗り色を使うなら負。
fn reached(reach: u32, index: i32, length: u32) -> i32 {
    if index >= 0 && u32(index) < length {
        return index;
    }
    let last = max(length, 1u) - 1u;
    var folded = u32(index);
    if index < 0 {
        folded = ~u32(index);
    }
    if reach == 1u || reach == 2u {
        if length == 0u {
            return -1;
        }
        let rest = folded % length;
        if reach == 1u {
            if index < 0 {
                return i32(last - rest);
            }
            return i32(rest);
        }
        if ((folded / length) & 1u) == 1u {
            return i32(last - rest);
        }
        return i32(rest);
    }
    if reach == 3u {
        if index < 0 {
            return 0;
        }
        return i32(last);
    }
    if reach == 4u {
        return -1;
    }
    return i32(min(folded, last));
}

fn floored_int(value: f32) -> i32 {
    let bits = bitcast<u32>(value);
    if (bits & 0x7fffffffu) > 0x7f800000u {
        return 0;
    }
    let down = floor(value);
    if (bitcast<u32>(down) & 0x7fffffffu) >= 0x4f000000u {
        return select(2147483647, -2147483647 - 1, down < 0.0);
    }
    return i32(down);
}

// 一つのテクセルを、混ぜる前の値にする。整数の形は 128 倍した整数、他は単精度の語。`column`・`row` が負なら塗り色。
// テクスチャの持たない要素の塗り色は 0・0・0・1。
fn loaded(view: View, picker: Picker, sheet: Sheet, column: i32, row: i32, scaled: bool) -> vec4<u32> {
    let outside = column < 0 || row < 0;
    let x = u32(max(column, 0));
    let y = u32(max(row, 0));
    let code = view.format & 15u;
    let present = (vec4<u32>(view.format) >> vec4<u32>(4u, 5u, 6u, 7u)) & vec4<u32>(1u);
    let has = present != vec4<u32>();
    if code == 3u {
        if outside {
            return select(vec4<u32>(0u, 0u, 0u, 0x3f800000u), picker.border, has);
        }
        let at = place_of(sheet, x, y, 16u);
        var made = vec4<u32>();
        for (var part = 0u; part < 4u; part++) {
            let raw = chunk(sheet, at + part * 4u, 4u);
            made[part] = raw.x | (raw.y << 8u) | (raw.z << 16u) | (raw.w << 24u);
        }
        return made;
    }
    var bytes = select(vec4<u32>(0u, 0u, 0u, 255u), picker.edge, has);
    if !outside {
        if code == 1u {
            bytes = chunk(sheet, place_of(sheet, x, y, 4u), 4u);
        } else {
            bytes = packed_texel(sheet, view.kind, x, y);
        }
    }
    if scaled {
        return bytes << vec4<u32>(7u);
    }
    var made = vec4<u32>(tables[UNIT + bytes.x], tables[UNIT + bytes.y], tables[UNIT + bytes.z], tables[UNIT + bytes.w]);
    if outside && (view.format & 256u) != 0u {
        made = select(vec4<u32>(0u, 0u, 0u, 0x3f800000u), picker.border, has);
    }
    return made;
}

// 端数が 0 なら混ぜない `across`。
fn toward(from_value: vec4<u32>, to: vec4<u32>, share: i32, scaled: bool) -> vec4<u32> {
    if share == 0 {
        return from_value;
    }
    return across(from_value, to, share, scaled);
}

// `share` / 256 だけ `to` の方へ寄せる。`scaled` は整数の値。単精度は非正規化数を 0 にして混ぜる。
fn across(from_value: vec4<u32>, to: vec4<u32>, share: i32, scaled: bool) -> vec4<u32> {
    if scaled {
        let a = bitcast<vec4<i32>>(from_value);
        let b = bitcast<vec4<i32>>(to);
        return bitcast<vec4<u32>>(a + (((b - a) * share) >> vec4<u32>(8u)));
    }
    let a = flush(from_value);
    let difference = stored_word(real(to) - real(a));
    let step = stored_word(real(difference) * (f32(share) / 256.0));
    return stored_word(real(a) + real(step));
}

// 一つの画素が読む奥行きの面 (番号が負なら縁の色) と、二面を混ぜる端数。
struct Slices {
    first: i32,
    second: i32,
    share: i32,
    mixed: bool,
}

fn slices_of(view: View, picker: Picker, level: u32, w: f32, blends: bool) -> Slices {
    if (view.format & 1024u) == 0u {
        return Slices(0, 0, 0, false);
    }
    let depth = max(view.depth >> min(level, view.count - 1u), 1u);
    let z = w * f32(depth);
    if !blends {
        return Slices(reached(picker.reach.z, floored_int(z), depth), 0, 0, false);
    }
    let fine = floored_int((z - 0.5) * 256.0);
    let first = reached(picker.reach.z, fine >> 8u, depth);
    let second = reached(picker.reach.z, (fine >> 8u) + 1, depth);
    return Slices(first, second, fine & 255, depth > 1u || first != second);
}

// 面 `slice` のテクセル。面が縁の色なら塗り色。
fn sliced(view: View, picker: Picker, sheet: Sheet, column: i32, row: i32, slice: i32, scaled: bool) -> vec4<u32> {
    var moved = sheet;
    moved.offset += u32(max(slice, 0)) * sheet.row * sheet.height;
    return loaded(view, picker, moved, select(column, -1, slice < 0), row, scaled);
}

fn deep_loaded(view: View, picker: Picker, sheet: Sheet, column: i32, row: i32, z: Slices, scaled: bool) -> vec4<u32> {
    var made = sliced(view, picker, sheet, column, row, z.first, scaled);
    if z.mixed {
        made = across(made, sliced(view, picker, sheet, column, row, z.second, scaled), z.share, scaled);
    }
    return made;
}

fn level_sample(view: View, picker: Picker, level: u32, u: f32, v: f32, w: f32, blends: bool, scaled: bool) -> vec4<u32> {
    let sheet = sheet_of(view, level);
    let z = slices_of(view, picker, level, w, blends);
    let x = u * f32(sheet.width);
    let y = v * f32(sheet.height);
    if !blends {
        let column = reached(picker.reach.x, floored_int(x), sheet.width);
        let row = reached(picker.reach.y, floored_int(y), sheet.height);
        return deep_loaded(view, picker, sheet, column, row, z, scaled);
    }
    let fine_x = floored_int((x - 0.5) * 256.0);
    let fine_y = floored_int((y - 0.5) * 256.0);
    let first_x = fine_x >> 8u;
    let first_y = fine_y >> 8u;
    var columns = array<vec4<u32>, 2>();
    let top = reached(picker.reach.y, first_y, sheet.height);
    let bottom = reached(picker.reach.y, first_y + 1, sheet.height);
    let left = reached(picker.reach.x, first_x, sheet.width);
    let right = reached(picker.reach.x, first_x + 1, sheet.width);
    for (var side = 0; side < 2; side++) {
        let column = select(left, right, side == 1);
        let above = deep_loaded(view, picker, sheet, column, top, z, scaled);
        let below = deep_loaded(view, picker, sheet, column, bottom, z, scaled);
        // 一つしかテクセルの無い向きは、隣が縁の色でなければ混ぜない。
        columns[side] = above;
        if sheet.height > 1u || top != bottom {
            columns[side] = across(above, below, fine_y & 255, scaled);
        }
    }
    if sheet.width > 1u || left != right {
        return across(columns[0], columns[1], fine_x & 255, scaled);
    }
    return columns[0];
}

// 一つの画素の標本。結果は四つの要素の単精度の語。
fn sample_one(view: View, picker: Picker, u: f32, v: f32, w: f32, lod: f32) -> vec4<u32> {
    // Rust の max・min と同じく、数でない値は他方を取る。
    var bounded = lod + picker.bias;
    if (bitcast<u32>(bounded) & 0x7fffffffu) > 0x7f800000u || bounded < picker.least {
        bounded = picker.least;
    }
    if bounded > picker.most {
        bounded = picker.most;
    }
    let last = f32(view.count - 1u);
    var clipped = bounded;
    if !(clipped > 0.0) {
        clipped = 0.0;
    }
    if clipped > last {
        clipped = last;
    }
    let step = floored_int(clipped * 256.0);
    let larger = bounded <= 0.0;
    var level = (step + 128) >> 8u;
    var share = 0;
    if (picker.blends & 4u) != 0u {
        level = step >> 8u;
        share = step & 255;
    }
    let blends = (picker.blends & select(1u, 2u, larger)) != 0u;
    let narrow = (view.format & 256u) != 0u;
    let scaled = (view.format & 15u) != 3u && picker.blends != 4u && (!narrow || blends);
    var near = level_sample(view, picker, u32(level), u, v, w, blends, scaled);
    if share != 0 {
        near = toward(near, level_sample(view, picker, u32(level) + 1u, u, v, w, blends, scaled), share, scaled);
    }
    if scaled {
        var mixed = bitcast<vec4<i32>>(near);
        if (view.format & 512u) != 0u {
            mixed = (mixed >> vec4<u32>(7u)) << vec4<u32>(7u);
        }
        let clamped_value = min(mixed, vec4<i32>(65535));
        let index = vec4<u32>(max(clamped_value, vec4<i32>()));
        return vec4<u32>(tables[SHARE + index.x], tables[SHARE + index.y], tables[SHARE + index.z], tables[SHARE + index.w]);
    }
    return near;
}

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

fn sample(view: u32, sampler_index: u32, at: Reg, given: bool, level: vec4<u32>) -> Reg {
    var made = Reg();
    var view_place = 0u;
    var sampler_place = 0u;
    if view < 128u {
        view_place = tables[VIEWS + view];
    }
    if sampler_index < 16u {
        sampler_place = tables[SAMPLERS + sampler_index];
    }
    if view_place == 0u || sampler_place == 0u {
        return made;
    }
    let found = view_at(view_place);
    let picker = picker_at(sampler_place);
    if found.count == 0u {
        return made;
    }
    let deep = (found.format & 1024u) != 0u;
    var last_layer = f32(max(found.depth, 1u) - 1u);
    if deep {
        last_layer = 0.0;
    }
    var lods = level;
    if given {
        // 渡した段は 1/256 の最も近い値にする。数でない値と無限大はそのまま。
        for (var lane = 0u; lane < 4u; lane++) {
            if (level[lane] & 0x7fffffffu) < 0x7f800000u {
                lods[lane] = bitcast<u32>(floor(bitcast<f32>(level[lane]) * 256.0 + 0.5) / 256.0);
            }
        }
    }
    if !given {
        let width = f32(sheet_of(found, 0u).width);
        let height = f32(sheet_of(found, 0u).height);
        let u = bitcast<vec4<f32>>(at[0]);
        let v = bitcast<vec4<f32>>(at[1]);
        var squares = vec2<f32>();
        for (var side = 1u; side <= 2u; side++) {
            let across = u[side] * width - u[0] * width;
            let down = v[side] * height - v[0] * height;
            var through = 0.0;
            if deep {
                let w = bitcast<vec4<f32>>(at[2]);
                through = w[side] * f32(found.depth) - w[0] * f32(found.depth);
            }
            squares[side - 1u] = across * across + down * down + through * through;
        }
        let x = bitcast<u32>(squares.x);
        let y = bitcast<u32>(squares.y);
        var larger = squares.x;
        if (x & 0x7fffffffu) > 0x7f800000u || squares.y > squares.x {
            larger = squares.y;
        }
        if (y & 0x7fffffffu) > 0x7f800000u {
            larger = squares.x;
        }
        lods = vec4<u32>(level_of(bitcast<u32>(larger)));
    }
    for (var lane = 0u; lane < 4u; lane++) {
        // 枚の番号の座標を偶数丸めして枚の中に止め (NaN は 0)、その枚の段の表から読む。
        let w = bitcast<f32>(at[2][lane]);
        let number = (bitcast<u32>(w) & 0x7fffffffu) <= 0x7f800000u;
        let layer = u32(clamp(round(select(0.0, w, number)), 0.0, last_layer));
        var seen = found;
        seen.levels = found.levels + layer * found.count * 4u;
        let value = sample_one(seen, picker, bitcast<f32>(at[0][lane]), bitcast<f32>(at[1][lane]), w, bitcast<f32>(lods[lane]));
        for (var part = 0u; part < 4u; part++) {
            made[part][lane] = value[part];
        }
    }
    return made;
}
