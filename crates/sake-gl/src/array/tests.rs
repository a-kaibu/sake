//! 頂点の配列の覚え方と、要素の読み方の試験。値の照合は guest/glarray と kikizake (Windows 実機)。

use crate::buffer::{Source, Target};
use sake_geom::Size;
use super::{Array, Arrays, CLIENT_DEPTH, Kind, PickKind, PlaceName, Pointing, Shape, Woven};
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;

#[test]
fn picks_are_read_by_their_kind() {
    let bytes = [1, 0xff, 0, 0x80, 7];
    let kinds = [(0x1401, 1, vec![1, 0xff, 0, 0x80, 7]), (0x1403, 2, vec![0xff01, 0x8000]), (0x1405, 4, vec![0x8000_ff01])];
    for (word, size, picks) in kinds {
        let kind = PickKind::new(word).unwrap();
        assert_eq!((kind.size(), kind.picks(&bytes)), (size, picks));
    }
}

#[test]
fn pointers_are_checked_in_order() {
    for (array, name) in Array::ALL.iter().zip(PlaceName::ALL) {
        let mut arrays = Arrays::START;
        arrays.enable(*array, true);
        let before = arrays;
        assert_eq!(arrays.point(*array, Shape { size: 9, kind: 0, stride: -1 }, 1), Err(GlError::InvalidEnum));
        let kind = array.kinds().first().unwrap().word();
        assert_eq!(arrays.point(*array, Shape { size: 9, kind, stride: 0 }, 1), Err(GlError::InvalidValue));
        let size = *array.sizes().first().unwrap();
        assert_eq!(arrays.point(*array, Shape { size, kind, stride: -1 }, 1), Err(GlError::InvalidValue));
        assert_eq!(arrays, before);
        arrays.point(*array, Shape { size, kind, stride: 7 }, 0x1234).unwrap();
        let track = arrays.get(*array);
        assert_eq!((track.size, track.kind.word(), track.stride, arrays.place(*name), track.enabled), (size, kind, 7, 0x1234, true));
        assert_eq!(Array::ALL.iter().filter(|other| arrays.get(**other) != before.get(**other)).count(), 1);
    }
    let mut arrays = Arrays::START;
    let taken = |array: Array, arrays: &mut Arrays| Kind::ALL.iter().filter(|kind| arrays.point(array, Shape { size: *array.sizes().first().unwrap(), kind: kind.word(), stride: 0 }, 0).is_ok()).count();
    assert_eq!(Array::ALL.iter().map(|array| taken(*array, &mut arrays)).collect::<Vec<_>>(), [4, 5, 8, 5, 4, 1]);
}

#[test]
fn woven_arrays_follow_their_form() {
    let mut arrays = Arrays::START;
    arrays.enable(Array::Index, true);
    arrays.enable(Array::Edge, true);
    let before = arrays;
    assert_eq!((arrays.weave(Woven { form: 0x2a1f, stride: -1 }, 0), arrays.weave(Woven { form: 0x2a2e, stride: 0 }, 0), arrays.weave(Woven { form: 0x2a20, stride: -1 }, 0)), (Err(GlError::InvalidEnum), Err(GlError::InvalidEnum), Err(GlError::InvalidValue)));
    assert_eq!(arrays, before);
    // GL_T2F_C4UB_V3F: 間を渡さなければ、一つ分の大きさになる。
    arrays.weave(Woven { form: 0x2a29, stride: 0 }, 100).unwrap();
    let shown = |arrays: &Arrays, array| {
        let track = arrays.get(array);
        track.enabled.then_some((track.size, track.kind, track.stride, track.at))
    };
    assert_eq!(Array::ALL.iter().map(|array| shown(&arrays, *array)).collect::<Vec<_>>(), [Some((3, Kind::Float, 24, 112)), None, Some((4, Kind::UnsignedByte, 24, 108)), None, Some((2, Kind::Float, 24, 100)), None]);
    // GL_N3F_V3F: 形に無い配列は、使わなくなるだけで並びは同じ。
    arrays.weave(Woven { form: 0x2a25, stride: 64 }, 0).unwrap();
    assert_eq!((shown(&arrays, Array::Normal), shown(&arrays, Array::Vertex), shown(&arrays, Array::Color)), (Some((3, Kind::Float, 64, 0)), Some((3, Kind::Float, 64, 12)), None));
    assert_eq!(arrays.get(Array::Color).at, 108);
}

#[test]
fn elements_become_their_calls() {
    let memory: Vec<u8> = (0..=255).collect();
    let mut read = |Source { at, .. }: Source, out: &mut [u8]| {
        let from = usize::try_from(at).unwrap();
        out.copy_from_slice(memory.get(from..from + out.len()).ok_or(at)?);
        Ok::<(), u32>(())
    };
    let mut arrays = Arrays::START;
    arrays.point(Array::Vertex, Shape { size: 2, kind: 0x1402, stride: 0 }, 0).unwrap();
    arrays.point(Array::Color, Shape { size: 3, kind: 0x1401, stride: 5 }, 1).unwrap();
    arrays.point(Array::Normal, Shape { size: 3, kind: 0x1400, stride: 0 }, 10).unwrap();
    arrays.point(Array::Index, Shape { size: 1, kind: 0x1401, stride: 0 }, 50).unwrap();
    arrays.point(Array::Coord, Shape { size: 1, kind: 0x1404, stride: 0 }, 0).unwrap();
    arrays.point(Array::Edge, Shape { size: 1, kind: 0x1401, stride: 2 }, 8).unwrap();
    let mut made = Vec::new();
    arrays.element(1, &mut read, &mut made).unwrap();
    assert_eq!(made, []);
    for array in Array::ALL {
        arrays.enable(*array, true);
    }
    arrays.element(1, &mut read, &mut made).unwrap();
    let color = [6.0f32, 7.0, 8.0].map(|part| part / 255.0);
    let normal = [13.0f32, 14.0, 15.0].map(|part| (2.0 * part + 1.0) / 255.0);
    let expected = [
        Command::Edge(10),
        Command::TexCoord([f32::from_bits(0x4ce0_c0a0), 0.0, 0.0, 1.0]),
        Command::Color([color[0], color[1], color[2], 1.0]),
        Command::Index(51.0),
        Command::Normal(normal),
        Command::Vertex([1284.0, 1798.0, 0.0, 1.0]),
    ];
    assert_eq!(made, expected);
    // 倍精度の一つの要素は 32 バイトまで。読めない配列より前の呼び出しは残る。
    made.clear();
    arrays.point(Array::Vertex, Shape { size: 4, kind: 0x140a, stride: 0 }, 0).unwrap();
    assert_eq!((arrays.element(8, &mut read, &mut made), made.len()), (Err(256), 5));
    // 負の番号は、番地の前へ回る。
    made.clear();
    for array in [Array::Edge, Array::Coord, Array::Color, Array::Index, Array::Normal] {
        arrays.enable(array, false);
    }
    arrays.point(Array::Vertex, Shape { size: 2, kind: 0x1402, stride: 0 }, 8).unwrap();
    arrays.element(u32::MAX, &mut read, &mut made).unwrap();
    assert_eq!(made, [Command::Vertex([1284.0, 1798.0, 0.0, 1.0])]);
}

#[test]
fn client_state_comes_back() {
    let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 16, height: 16 });
    assert_eq!(context.pop_client(), Err(GlError::StackUnderflow));
    for (mask, arrays_come, stores_come) in [(0, false, false), (1, false, true), (2, true, false), (u32::MAX, true, true)] {
        let (arrays, store) = (context.arrays, context.unpack);
        context.push_client(mask).unwrap();
        context.arrays.weave(Woven { form: 0x2a20, stride: 0 }, mask).unwrap();
        context.unpack.skip_rows = context.unpack.skip_rows.wrapping_add(1);
        context.pop_client().unwrap();
        assert_eq!((context.arrays == arrays, context.unpack == store), (arrays_come, stores_come));
    }
    for _ in 0..CLIENT_DEPTH {
        context.push_client(0).unwrap();
    }
    assert_eq!((context.push_client(0), context.client.len()), (Err(GlError::StackOverflow), CLIENT_DEPTH));
}

#[test]
fn forms_past_the_table_are_told_apart() {
    let past = |form| Woven { form, stride: 0 }.is_past_table();
    assert_eq!([0, 0x2a1f, 0x2a20, 0x2a2d, 0x2a2e, u32::MAX].map(past), [false, false, false, false, true, true]);
}

/// 属性の積み場の呼び出し。
#[derive(Clone, Copy, Debug)]
enum Client {
    Push(u32),
    Pop,
    Change(u32),
}

fn client_calls() -> impl proptest::strategy::Strategy<Value = Vec<Client>> {
    use proptest::prelude::*;
    let call = prop_oneof![
        3 => any::<u32>().prop_map(Client::Push),
        2 => Just(Client::Pop),
        2 => any::<u32>().prop_map(Client::Change),
    ];
    proptest::collection::vec(call, 0..80)
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(500))]

    #[test]
    fn client_state_follows_a_stack(calls in client_calls()) {
        let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        let mut model = Vec::new();
        for call in calls {
            match call {
                Client::Push(mask) => {
                    let expected = if model.len() < CLIENT_DEPTH {
                        model.push((mask, context.arrays, context.unpack, context.pack));
                        Ok(())
                    } else {
                        Err(GlError::StackOverflow)
                    };
                    proptest::prop_assert_eq!(context.push_client(mask), expected);
                }
                Client::Pop => {
                    let (mut arrays, mut unpack, mut pack) = (context.arrays, context.unpack, context.pack);
                    let expected = model.pop().map(|(mask, saved, saved_unpack, saved_pack)| {
                        if mask & 2 != 0 {
                            arrays = saved;
                        }
                        if mask & 1 != 0 {
                            (unpack, pack) = (saved_unpack, saved_pack);
                        }
                    });
                    proptest::prop_assert_eq!(context.pop_client(), expected.ok_or(GlError::StackUnderflow));
                    proptest::prop_assert!(context.arrays == arrays && context.unpack == unpack && context.pack == pack);
                }
                Client::Change(at) => {
                    context.arrays.weave(Woven { form: 0x2a20, stride: 0 }, at).unwrap();
                    context.unpack.skip_rows = at;
                    context.pack.skip_pixels = at;
                }
            }
        }
    }

    #[test]
    fn a_form_is_past_the_table_when_no_form_or_smaller_word_names_it(form in proptest::prop_oneof![0x2a00..0x2a50u32, proptest::prelude::any::<u32>()]) {
        proptest::prop_assert_eq!(Woven { form, stride: 0 }.is_past_table(), form >= 0x2a2e);
    }
}

#[test]
fn deleted_buffers_are_dropped_from_the_arrays() {
    let mut arrays = Arrays::START;
    arrays.bound.bind(Target::Array, 7);
    arrays.point(Array::Vertex, Shape { size: 2, kind: 0x1406, stride: 0 }, 16).unwrap();
    arrays.weave(Woven { form: 0x2a20, stride: 0 }, 32).unwrap();
    arrays.bound.bind(Target::Array, 9);
    arrays.point(Array::Color, Shape { size: 4, kind: 0x1401, stride: 0 }, 0).unwrap();
    assert_eq!((arrays.get(Array::Vertex).buffer, arrays.get(Array::Color).buffer), (7, 9));
    arrays.forget(7);
    assert_eq!((arrays.get(Array::Vertex).buffer, arrays.get(Array::Color).buffer, arrays.bound.get(Target::Array)), (0, 9, 9));
    arrays.forget(9);
    assert_eq!((arrays.get(Array::Color).buffer, arrays.bound.get(Target::Array)), (0, 0));
}

proptest::proptest! {
    #[test]
    fn each_unit_has_its_own_coordinates(word in 0x84b0u32..0x84d0, on in proptest::prelude::any::<bool>()) {
        let mut arrays = Arrays::START;
        arrays.enable(Array::Coord, on);
        let pointed = arrays.point_unit(word);
        proptest::prop_assert_eq!(pointed.is_ok(), (0x84c0..0x84c8).contains(&word));
        // 他の単位の配列は、単位 0 の入り切りと別。拒んだ語は向きを変えない。
        proptest::prop_assert_eq!(arrays.get(Array::Coord).enabled, on && !(0x84c1..0x84c8).contains(&word));
    }
}

/// 番号 0 の属性の配列は位置の配列の代わりになり、他の番号は位置の前に渡る。
#[test]
fn attributes_replace_the_position() {
    let mut arrays = Arrays::START;
    let pair = Shape { size: 2, kind: 0x1406, stride: 0 };
    arrays.point(Array::Vertex, pair, 0x100).unwrap();
    arrays.enable(Array::Vertex, true);
    for index in [0, 3] {
        arrays.point_attribute(Pointing { index, shape: pair, normalized: false }, 0x200).unwrap();
        arrays.enable_attribute(index, true).unwrap();
    }
    assert_eq!(arrays.point_attribute(Pointing { index: 16, shape: pair, normalized: false }, 0), Err(GlError::InvalidValue));
    assert_eq!(arrays.enable_attribute(16, true), Err(GlError::InvalidValue));
    let mut made = Vec::new();
    arrays.element(0, &mut |_, out: &mut [u8]| {
        out.fill(0);
        Ok::<(), ()>(())
    }, &mut made).unwrap();
    assert_eq!(made, [Command::VertexAttrib(3, [0.0, 0.0, 0.0, 1.0]), Command::VertexAttrib(0, [0.0, 0.0, 0.0, 1.0])]);
}

proptest::proptest! {
    #[test]
    fn a_refused_attribute_pointer_changes_nothing(index in 0u32..20, size in -1i32..6, kind in 0x13ffu32..0x140c, stride in -2i32..8) {
        let mut arrays = Arrays::START;
        let asked = arrays.point_attribute(Pointing { index, shape: Shape { size, kind, stride }, normalized: true }, 0x300);
        let taken = index < 16 && (1..=4).contains(&size) && stride >= 0 && Kind::new(kind).is_some();
        proptest::prop_assert_eq!(asked.is_ok(), taken);
        proptest::prop_assert_eq!(arrays == Arrays::START, !taken);
    }
}
