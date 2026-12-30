//! 頂点の配列の Kani の証明: 渡せる値だけを覚え、まとめた並びの配列は重ならない。

use super::{Array, Arrays, Kind, Track, Weave, Shape, Woven};
use crate::error::GlError;

/// 配列の一つ。
fn any_array() -> Array {
    let word: u32 = kani::any();
    kani::assume(0x8074 <= word && word <= 0x8079);
    let Some(array) = Array::new(word) else { unreachable!() };
    array
}

/// 覚えるのは、渡せる型・成分の数・負でない間だけで、型を先に確かめる。
#[kani::proof]
#[kani::unwind(9)]
fn gl_array_points() {
    let array = any_array();
    let (size, kind, stride, at): (i32, u32, i32, u32) = kani::any();
    let mut arrays = Arrays::START;
    let answer = arrays.point(array, Shape { size, kind, stride }, at);
    let known = match array {
        Array::Vertex | Array::Coord => matches!(kind, 0x1402 | 0x1404 | 0x1406 | 0x140a),
        Array::Normal => matches!(kind, 0x1400 | 0x1402 | 0x1404 | 0x1406 | 0x140a),
        Array::Color => matches!(kind, 0x1400..=0x1406 | 0x140a),
        Array::Index => matches!(kind, 0x1401 | 0x1402 | 0x1404 | 0x1406 | 0x140a),
        Array::Edge => kind == 0x1401,
    };
    let sized = match array {
        Array::Vertex => (2..=4).contains(&size),
        Array::Normal => size == 3,
        Array::Color => (3..=4).contains(&size),
        Array::Index | Array::Edge => size == 1,
        Array::Coord => (1..=4).contains(&size),
    };
    assert!(answer == if !known { Err(GlError::InvalidEnum) } else if !sized || stride < 0 { Err(GlError::InvalidValue) } else { Ok(()) });
    let track = arrays.get(array);
    if answer.is_ok() {
        assert!(track.size == size && track.kind.word() == kind && track.stride == stride && track.at == at && !track.enabled);
    } else {
        assert!(*track == array.start());
    }
}

/// 要素の番地は、詰めた並びなら要素の大きさ、他は間だけ離れ、一つの要素は 32 バイトに収まる。
#[kani::proof]
#[kani::unwind(1)]
fn gl_array_places() {
    let (word, size, stride, at, element): (u32, i32, i32, u32, u32) = kani::any();
    // 掛け算の回路が大きくならないように、間と要素の番号は小さい値を調べる。番地はどの値も調べる。
    kani::assume(1 <= size && size <= 4 && 0 <= stride && stride < 64 && element < 64);
    let Some(kind) = Kind::new(word) else { return };
    let track = Track { size, kind, stride, at, enabled: true, buffer: kani::any() };
    let gap = track.place(element.wrapping_add(1)).wrapping_sub(track.place(element));
    assert!(track.place(0) == at && gap == if stride == 0 { track.len() } else { stride.unsigned_abs() });
    assert!(1 <= track.len() && track.len() <= 32);
}

/// まとめた並びは、テクスチャの座標・色・法線・位置が隙間なく並び、渡さない間は全体の大きさになる。巻き戻しの回数は汎用の属性の数 (16) の比較の分。
#[kani::proof]
#[kani::unwind(17)]
fn gl_array_weaves() {
    let (form, at): (u32, u32) = kani::any();
    let mut arrays = Arrays::START;
    let answer = arrays.weave(Woven { form, stride: 0 }, at);
    let Some(weave) = Weave::new(form) else {
        assert!(answer == Err(GlError::InvalidEnum) && arrays == Arrays::START);
        return;
    };
    let mut next = at;
    for array in [Array::Coord, Array::Color, Array::Normal, Array::Vertex] {
        let track = arrays.get(array);
        if track.enabled {
            assert!(track.at == next);
            next = next.wrapping_add(track.len());
        }
    }
    let vertex = arrays.get(Array::Vertex);
    assert!(answer.is_ok() && vertex.enabled && vertex.size == weave.vertex);
    assert!(vertex.stride.cast_unsigned() == next.wrapping_sub(at) && !arrays.get(Array::Index).enabled && !arrays.get(Array::Edge).enabled);
}
