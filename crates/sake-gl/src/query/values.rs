//! 答える値の形。

use super::*;

/// 数 `value` (積み場の深さと限り) の整数の値。
///
/// # 契約
/// - 後: 下の 32 ビット @test(the_first_values_are_the_measured_ones)
pub(super) const fn count(value: usize) -> Value {
    let [a, b, c, d, ..] = value.to_le_bytes();
    Value::Int(i32::from_le_bytes([a, b, c, d]))
}

/// 語 `value` の整数の値 (glGetIntegerv は符号付きで返す)。
///
/// # 契約
/// - 後: 同じ 32 ビット @test(the_first_values_are_the_measured_ones)
pub(super) const fn word(value: u32) -> Value {
    Value::Int(value.cast_signed())
}

/// ビット数の値。
///
/// # 契約
/// - 後: 同じ数 @test(the_first_values_are_the_measured_ones)
pub(super) fn bits(value: u8) -> Value {
    Value::Int(i32::from(value))
}

/// 範囲の四つの値。
///
/// # 契約
/// - 後: 左、下、幅、高さ @test(changed_values_are_read_back)
pub(super) fn area(area: Area) -> Vec<Value> {
    vec![Value::Int(area.x), Value::Int(area.y), word(area.width), word(area.height)]
}

/// 行列の十六の値 (列の順)。
///
/// # 契約
/// - 後: 列ごとに上から @test(changed_values_are_read_back)
pub(super) fn matrix(matrix: &Matrix) -> Vec<Value> {
    matrix.0.iter().flat_map(|column| column.map(Value::Float)).collect()
}

/// 並びの全てを `kind` の値にする。
///
/// # 契約
/// - 後: 同じ順の値 @test(changed_values_are_read_back)
pub(super) fn each<const N: usize>(values: [f32; N], kind: fn(f32) -> Value) -> Vec<Value> {
    values.into_iter().map(kind).collect()
}

/// 実装の限りの値 (どの文脈でも同じ)。
///
/// # 契約
/// - 拒む: 限りの名前でなければ `None`
/// - 後: 測った値 @test(the_first_values_are_the_measured_ones)
pub(super) fn limit(name: u32) -> Option<Vec<Value>> {
    Some(match name {
        // GL_POINT_SIZE_RANGE・GL_LINE_WIDTH_RANGE と、その刻み。
        0xb12 | 0xb22 => vec![Value::Float(0.5), Value::Float(10.0)],
        0xb13 | 0xb23 => vec![Value::Float(0.125)],
        // GL_MAX_LIST_NESTING
        0xb31 => vec![word(NESTING)],
        // GL_MAX_EVAL_ORDER
        0xd30 => vec![Value::Int(30)],
        0xd31 => vec![count(LIGHTS)],
        // GL_MAX_CLIP_PLANES
        0xd32 => vec![Value::Int(6)],
        // GL_MAX_TEXTURE_SIZE
        0xd33 => vec![Value::Int(1024)],
        // GL_MAX_PIXEL_MAP_TABLE
        0xd34 => vec![Value::Int(65536)],
        // GL_MAX_ATTRIB_STACK_DEPTH
        0xd35 => vec![count(ATTRIB_DEPTH)],
        // GL_MAX_CLIENT_ATTRIB_STACK_DEPTH
        0xd3b => vec![count(CLIENT_DEPTH)],
        0xd36 => vec![count(MODELVIEW_DEPTH)],
        // GL_MAX_NAME_STACK_DEPTH
        0xd37 => vec![Value::Int(128)],
        0xd38 | 0xd39 => vec![count(OTHER_DEPTH)],
        0xd3a => vec![word(MAX_VIEWPORT); 2],
        // GL_SUBPIXEL_BITS
        0xd50 => vec![Value::Int(3)],
        _ => return None,
    })
}

/// 文脈を作ったときの値のまま変わらない値: 選択と折り返し、評価器の格子。変える関数を [`crate::command::Command`] に足すときに、文脈の欄に移す。
///
/// # 契約
/// - 拒む: この組の名前でなければ `None`
/// - 後: 測った初めの値 @test(the_first_values_are_the_measured_ones) @test(sake::guests glstate::the_default_host_matches_windows)
pub(super) fn at_start(name: u32) -> Option<Vec<Value>> {
    Some(match name {
        // GL_NAME_STACK_DEPTH・GL_FEEDBACK_BUFFER_SIZE・GL_FEEDBACK_BUFFER_TYPE・GL_SELECTION_BUFFER_SIZE
        0xd70 | 0xdf1 | 0xdf2 | 0xdf4 => vec![Value::Int(0)],
        // GL_RENDER_MODE は GL_RENDER。
        0xc40 => vec![Value::Int(0x1c00)],
        // GL_MAP1_GRID_SEGMENTS
        0xdd1 => vec![Value::Int(1)],
        // GL_MAP1_GRID_DOMAIN・GL_MAP2_GRID_DOMAIN・GL_MAP2_GRID_SEGMENTS
        0xdd0 => each([0.0, 1.0], Value::Float),
        0xdd2 => each([0.0, 1.0, 0.0, 1.0], Value::Float),
        0xdd3 => vec![Value::Int(1); 2],
        // GL_MAX_ELEMENTS_VERTICES_WIN・GL_MAX_ELEMENTS_INDICES_WIN
        0x80e8 => vec![Value::Int(256)],
        0x80e9 => vec![Value::Int(2048)],
        _ => return None,
    })
}

/// 画素の形式で決まる値。
///
/// # 契約
/// - 拒む: 形式の名前でなければ `None`
/// - 後: 形式の値 @test(the_first_values_are_the_measured_ones)
pub(super) fn of_format(format: Format, [red, green, blue]: [u8; 3], name: u32) -> Option<Vec<Value>> {
    let indexed = matches!(format.kind, Kind::Index);
    let (_, [accum_red, accum_green, accum_blue, accum_alpha]) = format.accum();
    Some(vec![match name {
        // GL_INDEX_MODE・GL_RGBA_MODE・GL_DOUBLEBUFFER・GL_STEREO
        0xc30 => Value::Bool(indexed),
        0xc31 => Value::Bool(!indexed),
        0xc32 => Value::Bool(matches!(format.buffers, Buffers::Double)),
        0xc33 => Value::Bool(false),
        // GL_AUX_BUFFERS
        0xc00 => Value::Int(0),
        0xd51 => bits(format.index_bits()),
        0xd52 => bits(red),
        0xd53 => bits(green),
        0xd54 => bits(blue),
        0xd55 => bits(format.alpha_bits()),
        0xd56 => bits(format.depth.bits()),
        0xd57 => bits(STENCIL_BITS),
        0xd58 => bits(accum_red),
        0xd59 => bits(accum_green),
        0xd5a => bits(accum_blue),
        0xd5b => bits(accum_alpha),
        _ => return None,
    }])
}

/// 画像の並びの値。`at` は GL_UNPACK_SWAP_BYTES・GL_PACK_SWAP_BYTES からの番号。
///
/// # 契約
/// - 拒む: 番号が 6 以上なら `None`
/// - 後: glPixelStore で入れた値 @test(changed_values_are_read_back)
pub(super) fn of_store(store: &Store, at: u32) -> Option<Vec<Value>> {
    Some(vec![match at {
        0 => Value::Bool(store.swap),
        1 => Value::Bool(store.lsb_first),
        2 => word(store.row_length),
        3 => word(store.skip_rows),
        4 => word(store.skip_pixels),
        5 => word(store.alignment.bytes()),
        _ => return None,
    }])
}
