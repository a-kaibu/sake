// texture/cube.rs と同じ立方体テクスチャの標本。規則はそちら。

// 一回の演算ごとに結果を書き戻し、非正規化数は 0 にする。
fn held(value: f32) -> f32 {
    return real(stored_word(vec4<f32>(value))).x;
}

fn over(top: f32, bottom: f32) -> f32 {
    return held(bitcast<f32>(divided_one(bitcast<u32>(top), bitcast<u32>(bottom))));
}

fn negative(value: f32) -> bool {
    return (bitcast<u32>(value) >> 31u) != 0u;
}

fn face_of(toward_word: vec3<f32>) -> u32 {
    let size = abs(toward_word);
    if size.x >= size.y && size.x >= size.z {
        return select(0u, 1u, negative(toward_word.x));
    }
    if size.y >= size.z {
        return select(2u, 3u, negative(toward_word.y));
    }
    return select(4u, 5u, negative(toward_word.z));
}

// 向きを、面の横、縦、法線の成分にする。
fn turned(face: u32, d: vec3<f32>) -> vec3<f32> {
    switch face {
        case 0u: { return vec3<f32>(-d.z, -d.y, d.x); }
        case 1u: { return vec3<f32>(d.z, -d.y, -d.x); }
        case 2u: { return vec3<f32>(d.x, d.z, d.y); }
        case 3u: { return vec3<f32>(d.x, -d.z, -d.y); }
        case 4u: { return vec3<f32>(d.x, -d.y, d.z); }
        default: { return vec3<f32>(-d.x, -d.y, -d.z); }
    }
}

fn projected(face: u32, toward_word: vec3<f32>) -> vec2<f32> {
    let parts = turned(face, toward_word);
    let size = abs(parts.z);
    return vec2<f32>(
        held(held(over(parts.x, size) + 1.0) * 0.5),
        held(held(over(parts.y, size) + 1.0) * 0.5),
    );
}

// 面の段の大きさと場所。面ごとに `view.count` 段が並ぶ。
fn face_sheet(view: View, face: u32, level: u32) -> Sheet {
    var moved = view;
    moved.levels += face * view.count * 4u;
    return sheet_of(moved, level);
}

struct Crossed {
    face: u32,
    column: i32,
    row: i32,
}

// 面の外に一つだけ出たテクセルの、隣の面と座標。
fn crossed(face: u32, column: i32, row: i32, edge: i32) -> Crossed {
    let outside = vec2<bool>(column < 0 || column >= edge, row < 0 || row >= edge);
    var across_part = column * 2 + 1 - edge;
    if outside.x {
        across_part = select(edge, -edge, column < 0);
    }
    var down_part = row * 2 + 1 - edge;
    if outside.y {
        down_part = select(edge, -edge, row < 0);
    }
    let out_part = edge - 1;
    var d = vec3<i32>();
    switch face {
        case 0u: { d = vec3<i32>(out_part, -down_part, -across_part); }
        case 1u: { d = vec3<i32>(-out_part, -down_part, across_part); }
        case 2u: { d = vec3<i32>(across_part, out_part, down_part); }
        case 3u: { d = vec3<i32>(across_part, -out_part, -down_part); }
        case 4u: { d = vec3<i32>(across_part, -down_part, out_part); }
        default: { d = vec3<i32>(-across_part, -down_part, -out_part); }
    }
    var next = 4u;
    if abs(d.x) == edge {
        next = select(0u, 1u, d.x < 0);
    } else if abs(d.y) == edge {
        next = select(2u, 3u, d.y < 0);
    } else if d.z < 0 {
        next = 5u;
    }
    var seen = vec2<i32>();
    switch next {
        case 0u: { seen = vec2<i32>(-d.z, -d.y); }
        case 1u: { seen = vec2<i32>(d.z, -d.y); }
        case 2u: { seen = vec2<i32>(d.x, d.z); }
        case 3u: { seen = vec2<i32>(d.x, -d.z); }
        case 4u: { seen = vec2<i32>(d.x, -d.y); }
        default: { seen = vec2<i32>(-d.x, -d.y); }
    }
    let index = clamp((seen + vec2<i32>(edge)) >> vec2<u32>(1u), vec2<i32>(), vec2<i32>(out_part));
    return Crossed(next, index.x, index.y);
}

fn cube_nearest(view: View, picker: Picker, face: u32, level: u32, at: vec2<f32>, scaled: bool) -> vec4<u32> {
    let sheet = face_sheet(view, face, level);
    let edge = i32(sheet.width);
    let column = clamp(floored_int(held(at.x * f32(edge))), 0, edge - 1);
    let row = clamp(floored_int(held(at.y * f32(edge))), 0, edge - 1);
    return loaded(view, picker, sheet, column, row, scaled);
}

// 128 倍した 8 ビットの値の整数の語。
fn cube_linear(view: View, picker: Picker, face: u32, level: u32, at: vec2<f32>) -> vec4<u32> {
    let edge = i32(face_sheet(view, face, level).width);
    let x = floored_int(held(held(held(at.x * f32(edge)) - 0.5) * 256.0));
    let y = floored_int(held(held(held(at.y * f32(edge)) - 0.5) * 256.0));
    let right = f32(x & 255) / 256.0;
    let lower = f32(y & 255) / 256.0;
    let left = 1.0 - right;
    let upper = 1.0 - lower;
    var weights = array<f32, 4>(held(left * upper), held(left * lower), held(right * upper), held(right * lower));
    var columns = array<i32, 4>();
    var rows = array<i32, 4>();
    var skipped = 4u;
    for (var corner = 0u; corner < 4u; corner++) {
        columns[corner] = (x >> 8u) + i32(corner >> 1u);
        rows[corner] = (y >> 8u) + i32(corner & 1u);
        if (columns[corner] < 0 || columns[corner] >= edge) && (rows[corner] < 0 || rows[corner] >= edge) {
            skipped = corner;
        }
    }
    var spread = 0.0;
    if skipped < 4u {
        spread = held(weights[skipped] * (1.0 / 3.0));
    }
    var sums = vec4<u32>();
    for (var corner = 0u; corner < 4u; corner++) {
        if corner == skipped {
            continue;
        }
        var seen = Crossed(face, columns[corner], rows[corner]);
        if columns[corner] < 0 || columns[corner] >= edge || rows[corner] < 0 || rows[corner] >= edge {
            seen = crossed(face, columns[corner], rows[corner], edge);
        }
        let texel = loaded(view, picker, face_sheet(view, seen.face, level), seen.column, seen.row, false);
        let weight = stored_word(vec4<f32>(held(weights[corner] + spread)));
        sums = added(sums, multiplied(texel, weight));
    }
    let whole = multiplied(multiplied(sums, vec4<u32>(0x437f0000u)), vec4<u32>(0x43000000u));
    return bitcast<vec4<u32>>(vec4<i32>(round(real(whole))));
}

fn cube_value(view: View, picker: Picker, toward_word: vec3<f32>, lod: f32) -> vec4<u32> {
    let face = face_of(toward_word);
    let at = projected(face, toward_word);
    let chosen = chosen_of(view, picker, lod);
    let blends = (picker.blends & select(1u, 2u, chosen.larger)) != 0u;
    let scaled = picker.blends != 4u;
    var near = vec4<u32>();
    for (var step_number = 0u; step_number < 2u; step_number++) {
        if step_number == 1u && chosen.share == 0 {
            break;
        }
        let level = u32(chosen.level) + step_number;
        var value = vec4<u32>();
        if scaled && blends {
            value = cube_linear(view, picker, face, level, at);
        } else {
            value = cube_nearest(view, picker, face, level, at, scaled);
        }
        if step_number == 0u {
            near = value;
        } else {
            near = across(near, value, chosen.share, scaled);
        }
    }
    if scaled {
        return shaded_of(view, near);
    }
    return near;
}

// texture/cube.rs の `slopes` と同じ段。
fn cube_stepped(toward_word: vec3<f32>, steps: array<vec3<f32>, 2>, half_edge: f32) -> u32 {
    let face = face_of(toward_word);
    let parts = turned(face, toward_word);
    let size = abs(parts.z);
    var lengths = vec2<f32>();
    for (var side = 0u; side < 2u; side++) {
        let moved = turned(face, steps[side]);
        var length_squared = 0.0;
        for (var part = 0u; part < 2u; part++) {
            let along = over(parts[part], size);
            let step_size = held(over(held(moved[part] - held(along * moved.z)), size) * half_edge);
            length_squared = held(length_squared + held(step_size * step_size));
        }
        lengths[side] = length_squared;
    }
    return level_of(longer(lengths.x, lengths.y));
}

// sample_d の段: 画素ごとの向きと傾き。
fn cube_gradients(view: View, at: Reg, across: Reg, down: Reg) -> vec4<u32> {
    let half_edge = f32(face_sheet(view, 0u, 0u).width) * 0.5;
    var made = vec4<u32>();
    for (var lane = 0u; lane < 4u; lane++) {
        let toward_word = vec3<f32>(bitcast<f32>(at[0][lane]), bitcast<f32>(at[1][lane]), bitcast<f32>(at[2][lane]));
        let first = vec3<f32>(bitcast<f32>(across[0][lane]), bitcast<f32>(across[1][lane]), bitcast<f32>(across[2][lane]));
        let second = vec3<f32>(bitcast<f32>(down[0][lane]), bitcast<f32>(down[1][lane]), bitcast<f32>(down[2][lane]));
        made[lane] = cube_stepped(toward_word, array<vec3<f32>, 2>(first, second), half_edge);
    }
    return made;
}

fn cube_levels(view: View, at: Reg) -> vec4<u32> {
    let half_edge = f32(face_sheet(view, 0u, 0u).width) * 0.5;
    let u = bitcast<vec4<f32>>(at[0]);
    let v = bitcast<vec4<f32>>(at[1]);
    let w = bitcast<vec4<f32>>(at[2]);
    let first = vec3<f32>(u[0], v[0], w[0]);
    var made = vec4<u32>();
    for (var lane = 0u; lane < 4u; lane++) {
        let toward_word = vec3<f32>(u[lane], v[lane], w[lane]);
        var steps = array<vec3<f32>, 2>();
        for (var side = 1u; side <= 2u; side++) {
            steps[side - 1u] = vec3<f32>(held(u[side] - first.x), held(v[side] - first.y), held(w[side] - first.z));
        }
        made[lane] = cube_stepped(toward_word, steps, half_edge);
    }
    return made;
}
