//! 構造体の変換の試験。

use proptest::prelude::*;

use super::{
    CREATE, DELETE_ITEM, DRAW_ITEM, Field, MEASURE_ITEM, MINMAX, Misfit, PAINT, POINT, POSITION, Process, RECT, RECTS, merge, narrow, thin_len, wide_len, widen,
};
use crate::names::{Handles, Names};

/// 実体が 0x2F と 0x40_0000 で、セレクター 0x37 だけが 0x50_0000 を指すプログラム。
#[derive(Default)]
struct Program(Handles);

impl Names for Program {
    fn narrow(&mut self, value: u32) -> Option<u16> {
        self.0.narrow(value)
    }

    fn wide(&self, value: u16) -> u32 {
        self.0.wide(value)
    }
}

impl Process for Program {
    fn instance(&self) -> (u16, u32) {
        (0x2F, 0x40_0000)
    }

    fn name(&self, far: u32) -> Option<u32> {
        match (far >> 16, far & 0xFFFF) {
            (0, number) => Some(number),
            (0x37, offset) => 0x50_0000_u32.checked_add(offset),
            _ => None,
        }
    }
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

#[test]
fn lengths_match_the_headers() {
    // 左が Windows 3.1、右が Win32 (32 ビット) の sizeof。
    let sizes: [(&[Field], usize, usize); 10] = [
        (RECT, 8, 16),
        (POINT, 4, 8),
        (MINMAX, 20, 40),
        (PAINT, 32, 48),
        (POSITION, 14, 28),
        (RECTS, 24, 48),
        (CREATE, 34, 48),
        (DRAW_ITEM, 26, 48),
        (MEASURE_ITEM, 14, 24),
        (DELETE_ITEM, 12, 20),
    ];
    for (fields, thin, wide) in sizes {
        assert_eq!((thin_len(fields), wide_len(fields)), (thin, wide), "{fields:?}");
    }
}

#[test]
fn structures_keep_their_values() {
    let mut program = Program::default();
    // WINDOWPOS: ハンドルと HWND_TOPMOST と、負の位置と、16 ビットを超える位置と旗。
    let wide = longs(&[0x1_0234, 0xFFFF_FFFF, 0xFFFF_FFFB, 7, 0x1_0000, 0xFFFE_0000, 0x1234_8015]);
    let thin = words(&[0x234, 0xFFFF, 0xFFFB, 7, 0x7FFF, 0x8000, 0x8015]);
    assert_eq!(narrow(&mut program, POSITION, &wide), Ok(thin.clone()));
    assert_eq!(widen(&program, POSITION, &thin), Ok(longs(&[0x1_0234, 0xFFFF_FFFF, 0xFFFF_FFFB, 7, 0x7FFF, 0xFFFF_8000, 0x8015])));
    // PAINTSTRUCT の後ろはどちらでも同じバイト。
    let tail: Vec<u8> = (1..=16).collect();
    let (mut wide, mut thin) = (longs(&[0x1_0234, 1, 0, 0, 640, 480, 0, 0]), words(&[0x234, 1, 0, 0, 640, 480, 0, 0]));
    wide.extend(&tail);
    thin.extend(&tail);
    assert_eq!((narrow(&mut program, PAINT, &wide), widen(&program, PAINT, &thin)), (Ok(thin), Ok(wide)));
}

#[test]
fn creation_carries_modules_and_names() {
    let mut program = Program::default();
    let wide = longs(&[0x1234_5678, 0x40_0000, 0, 0x1_0234, 4, 3, 2, 1, 0x80CF_0000, 0x50_0010, 0xC001, 8]);
    let narrowed = |title: u32, class: u32| {
        [&longs(&[0x1234_5678])[..], &words(&[0x2F, 0, 0x234, 4, 3, 2, 1]), &longs(&[0x80CF_0000, title, class, 8])].concat()
    };
    assert_eq!(narrow(&mut program, CREATE, &wide), Ok(narrowed(0, 0)));
    assert_eq!(widen(&program, CREATE, &narrowed(0x37_0010, 0xC001)), Ok(wide));
    assert_eq!(widen(&program, CREATE, &narrowed(0x3F_0010, 0)), Err(Misfit::Pointer));
    // 実体が 0 なら 0 のまま。
    assert_eq!(narrow(&mut program, &[Field::Instance], &longs(&[0])), Ok(words(&[0])));
    assert_eq!(widen(&program, &[Field::Instance], &words(&[0])), Ok(longs(&[0])));
}

#[test]
fn broken_structures_are_refused() {
    let mut program = Program::default();
    for len in [0, 15, 17] {
        assert_eq!(narrow(&mut program, RECT, &vec![0; len]), Err(Misfit::Length));
    }
    for len in [0, 7, 9] {
        assert_eq!(widen(&program, RECT, &vec![0; len]), Err(Misfit::Length));
    }
    assert_eq!(narrow(&mut program, &[Field::Handle, Field::Handle], &longs(&[0x1_0300])), Err(Misfit::Length));
    assert_eq!(program.wide(0x300), 0x1_0300);
    let used = (0x2_0000..0x8_0000).step_by(4).take_while(|value| program.narrow(*value).is_some()).count();
    assert_eq!(used, 0x3F80);
    assert_eq!(narrow(&mut program, &[Field::Handle], &longs(&[0x7777_0000])), Err(Misfit::Numbers));
}

#[test]
fn untouched_fields_keep_wide_values() {
    let mut program = Program::default();
    let wide = longs(&[0x1_0234, 0, 0x2_0000, 5, 6, 7, 0x1234_0015]);
    let Ok(before) = narrow(&mut program, POSITION, &wide) else { panic!("WINDOWPOS は変えられる") };
    assert_eq!(merge(&program, POSITION, &wide, &before, &before), Ok(wide.clone()));
    let after = words(&[0x234, 0xFFFE, 0x7FFF, 0xFFFF, 6, 7, 0x15]);
    assert_eq!(merge(&program, POSITION, &wide, &before, &after), Ok(longs(&[0x1_0234, 0xFFFF_FFFE, 0x2_0000, 0xFFFF_FFFF, 6, 7, 0x1234_0015])));
    let (long_wide, long_thin) = ([&wide[..], &[0]].concat(), [&before[..], &[0]].concat());
    for (wide, before, after) in [(&long_wide, &before, &before), (&wide, &long_thin, &before), (&wide, &before, &long_thin), (&before, &before, &before)] {
        assert_eq!(merge(&program, POSITION, wide, before, after), Err(Misfit::Length));
    }
    assert_eq!(merge(&program, &[Field::Far], &longs(&[0]), &longs(&[0]), &longs(&[0x3F_0000])), Err(Misfit::Pointer));
}

fn field() -> impl Strategy<Value = Field> {
    let plain = prop::sample::select(vec![Field::Int, Field::Word, Field::Long, Field::Handle, Field::Far, Field::Instance]);
    prop_oneof![6 => plain, 1 => (0..20_u8).prop_map(Field::Bytes)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書き換えられた欄だけが新しい値になり、残りは 16 ビットに入らなかった元の値を保つ。
    #[test]
    fn merging_keeps_untouched_fields(fields in prop::collection::vec((field(), any::<bool>(), prop::array::uniform20(any::<u8>()), prop::array::uniform20(any::<u8>())), 0..8), extra in 0..3_u8) {
        let program = Program::default();
        let shape: Vec<Field> = fields.iter().map(|(field, _, _, _)| *field).collect();
        let (mut wide, mut before, mut after, mut expected) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (field, touched, kept, mut fresh) in fields {
            // 表に在るセレクターだけを指す。
            fresh[2..4].copy_from_slice(&[0x37, 0]);
            let (thin_size, wide_size) = (thin_len(&[field]), wide_len(&[field]));
            wide.extend(&kept[..wide_size]);
            before.extend(&kept[..thin_size]);
            let new = if touched { fresh } else { kept };
            after.extend(&new[..thin_size]);
            let changed = kept[..thin_size] != new[..thin_size];
            expected.extend(if changed { widen(&program, &[field], &new[..thin_size]).unwrap_or_default() } else { kept[..wide_size].to_vec() });
        }
        prop_assert_eq!((thin_len(&shape), wide_len(&shape)), (before.len(), wide.len()));
        prop_assert_eq!(merge(&program, &shape, &wide, &before, &after), Ok(expected));
        // 一つでも余れば、形が違う。
        match extra {
            0 => wide.push(0),
            1 => before.push(0),
            _ => after.push(0),
        }
        prop_assert_eq!(merge(&program, &shape, &wide, &before, &after), Err(Misfit::Length));
    }
}
