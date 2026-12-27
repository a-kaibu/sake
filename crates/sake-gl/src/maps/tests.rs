//! 決まった入力と性質で確かめる。

use super::{Entry, MapName, Maps};
use crate::error::GlError;

/// 値の並びをバイトにして、また値の並びにしたもの。
fn through<T: Entry>(values: &[T]) -> (usize, Vec<T>) {
    let mut bytes = Vec::new();
    for value in values {
        value.put(&mut bytes);
    }
    (bytes.len(), T::list(&bytes))
}

#[test]
fn entries_come_back_as_measured() {
    assert_eq!((through(&[1.5f32, -2.0]), through(&[1u32, 0xffee_ddcc]), through(&[1u16, 0xfedc, 7])), ((8, vec![1.5, -2.0]), (8, vec![1, 0xffee_ddcc]), (6, vec![1, 0xfedc, 7])));
    for word in 0..=u16::MAX {
        assert_eq!((u16::of_index(word.to_index()), u16::of_level(crate::component::Component::color(word))), (word, word));
    }
    assert_eq!((2.5f32.to_index(), f32::of_index(-3), f32::of_level(0.25)), (3, -3.0, 0.25));
    assert_eq!((u32::MAX.to_index(), u32::of_index(-1), u32::of_level(1.0)), (-1, u32::MAX, 0xffff_f700));
    assert_eq!([0, 0x8000_0000, u32::MAX, 0x1234_5678].map(|word| u32::of_level(word.to_level())), [0, 0x7fff_ff80, 0xffff_ff00, 0x1234_5680]);
    assert_eq!([1.5f32, -2.0].map(f32::to_level), [1.0, 0.0]);
}

#[test]
fn sizes_are_checked() {
    assert_eq!(MapName::sized(0xc7a, -1), Err(GlError::InvalidEnum));
    assert_eq!([-1, 65537, 3, 0].map(|count| MapName::sized(0xc75, count)), [Err(GlError::InvalidValue); 4]);
    assert_eq!([MapName::sized(0xc75, 65536), MapName::sized(0xc76, 3), MapName::sized(0xc76, 0)], [Ok((MapName::IndexToAlpha, 65536)), Ok((MapName::RedToRed, 3)), Ok((MapName::RedToRed, 0))]);
}

#[test]
fn tables_are_read_back() {
    let mut maps = Maps::default();
    for (place, name) in MapName::ALL.iter().enumerate() {
        assert_eq!((maps.size(*name), maps.get::<f32>(*name)), (1, vec![0.0]));
        let value = [0.125, 0.25, 0.5, 1.0].map(|value| value * if place < 2 { 64.0 } else { 1.0 });
        maps.set(*name, &value);
        assert_eq!(maps.get::<f32>(*name), value);
        assert_eq!(maps.size(*name), 4);
    }
    let bytes = [1, 0, 2, 0];
    for (table, value) in [(u16::table(&bytes), vec![1, 2]), (u32::table(&bytes), vec![0x2_0001]), (f32::table(&5.0f32.to_le_bytes()), vec![5])] {
        maps.fill(MapName::IndexToIndex, &table);
        assert_eq!(maps.get::<u32>(MapName::IndexToIndex), value);
    }
    maps.set::<u16>(MapName::RedToRed, &[]);
    maps.set::<u32>(MapName::IndexToIndex, &[]);
    assert_eq!((maps.get::<f32>(MapName::RedToRed), maps.get::<u32>(MapName::IndexToIndex)), (vec![0.0], vec![0]));
}

#[test]
fn lookups_wrap_and_stop() {
    let mut maps = Maps::default();
    maps.set(MapName::IndexToIndex, &[5u16, 6, 7, 8]);
    maps.set(MapName::StencilToStencil, &[9u16]);
    maps.set(MapName::IndexToGreen, &[0.25f32, 0.5]);
    maps.set(MapName::BlueToBlue, &[0.25f32, 0.5, 0.75]);
    assert_eq!([maps.index(false, 6.9), maps.index(false, -1.0), maps.index(true, 200.0)], [7.0, 8.0, 9.0]);
    assert_eq!(maps.color(3.0), [0.0, 0.5, 0.0, 0.0]);
    assert_eq!([0.0, 0.5, 0.7, 1.0].map(|blue| maps.levels([0.0, 0.0, blue, 0.0])[2]), [0.25, 0.5, 0.75, 0.75]);
}
