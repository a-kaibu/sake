//! 構造体の形の試験。

use proptest::prelude::*;
use sake_win16::layout::{LOGFONT, Misfit, Process, narrow};
use sake_win16::names::Names;

use super::*;

/// ハンドルも番地も持たない構造体だけを変える間の、対応を引かれないもの。
struct Plain;

impl Names for Plain {
    fn narrow(&mut self, _: u32) -> Option<u16> {
        None
    }
    fn wide(&self, _: u16) -> u32 {
        0
    }
}

impl Process for Plain {
    fn instance(&self) -> (u16, u32) {
        (0, 0)
    }
    fn name(&self, _: u32) -> Option<u32> {
        None
    }
}

/// 値の下の語を並べたもの。
fn lows(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| low(*value)).collect()
}

/// 前から詰めた `parts` を長さ `N` にする。
fn filled<const N: usize>(parts: &[&[u8]]) -> [u8; N] {
    let mut all = parts.concat();
    all.resize(N, 0xEE);
    *all.first_chunk().unwrap()
}

proptest! {
    #[test]
    fn a_point_is_two_signed_words(x: i16, y: i16) {
        let packed = u32::from_le_bytes([x.to_le_bytes(), y.to_le_bytes()].concat()[..].try_into().unwrap());
        prop_assert_eq!(point(packed).map(u32::cast_signed), [i32::from(x), i32::from(y)]);
    }

    /// POINT の並びは一つずつ広がり、負の個数は断る。
    #[test]
    fn points_widen_one_by_one(values in prop::collection::vec(any::<[i16; 2]>(), 0..20), negative in i32::MIN..0) {
        let thin: Vec<u8> = values.iter().flatten().flat_map(|value| value.to_le_bytes()).collect();
        prop_assert_eq!(points_len(u32::try_from(values.len()).unwrap()), Some(thin.len()));
        let wide: Vec<i32> = words(&points(&thin)).into_iter().map(u32::cast_signed).collect();
        prop_assert_eq!(wide, values.iter().flatten().map(|value| i32::from(*value)).collect::<Vec<_>>());
        prop_assert_eq!(points_len(negative.cast_unsigned()), None);
    }

    /// 4 バイトずつの値は、並べて読み戻せる。
    #[test]
    fn words_and_bytes_undo_each_other(values: Vec<u32>) {
        prop_assert_eq!(words(&bytes(&values)), values);
    }

    /// 数の欄は下の語、色と画素の番地の無い欄は決まった形になる。LOGFONT は欄の表の変換と同じになる。
    #[test]
    fn drawing_objects_shrink_to_their_low_words(kind: u32, width: u32, height: u32, stride: u32, planes: u8, bits: u8, color: u32, weights in prop::array::uniform5(-0x8000_i32..0x8000), rest: [[u8; 20]; 2], stray: u32) {
        let bitmap = [&bytes(&[kind, width, height, stride])[..], &[planes, 0, bits, 0], &[0; 4]].concat();
        prop_assert_eq!(object(24, &filled(&[&bitmap])), Some([&lows(&[kind, width, height, stride])[..], &[planes, bits, 0, 0, 0, 0]].concat()));
        prop_assert_eq!(object(12, &filled(&[&bytes(&[kind, color, width])])), Some([&lows(&[kind])[..], &color.to_le_bytes(), &lows(&[width])].concat()));
        prop_assert_eq!(object(16, &filled(&[&bytes(&[kind, width, height, color])])), Some([&lows(&[kind, width, height])[..], &color.to_le_bytes()].concat()));
        let font: [u8; OBJECT] = filled(&[&bytes(&weights.map(i32::cast_unsigned)), &rest.concat()]);
        let by_table: Result<Vec<u8>, Misfit> = narrow(&mut Plain, LOGFONT, &font);
        prop_assert_eq!(object(60, &font), Some(by_table.unwrap()));
        if ![12, 16, 24, 60].contains(&stray) {
            prop_assert_eq!(object(stray, &font), None);
        }
    }

    /// 寸法は下の語、文字と印はバイトのまま、後ろの三つの寸法は印の後ろへ移る。
    #[test]
    fn text_metrics_reorder_their_fields(sizes: [u32; 8], late: [u32; 3], marks: [u8; 9]) {
        let wide: [u8; METRICS] = filled(&[&bytes(&sizes), &bytes(&late), &marks]);
        let [first, last, default, wrap, italic, underlined, struck, pitch, set] = marks;
        let expected = [&lows(&sizes)[..], &[italic, underlined, struck, first, last, default, wrap, pitch, set], &lows(&late)].concat();
        prop_assert_eq!(metrics(&wide), expected);
    }

    #[test]
    fn an_extent_packs_into_a_long(width: u16, height: u16) {
        let size: [u8; 8] = filled(&[&bytes(&[u32::from(width), u32::from(height)])]);
        prop_assert_eq!(extent(&size).to_le_bytes().to_vec(), [width.to_le_bytes(), height.to_le_bytes()].concat());
    }

    /// 欄の並びは WNDCLASS16: 語、番地、語が七つ、番地が二つ。
    #[test]
    fn a_window_class_reads_every_field(style: u16, procedure: u32, middle: [u16; 6], menu: u32, name: u32) {
        let class: [u8; CLASS_THIN] = filled(&[&style.to_le_bytes(), &procedure.to_le_bytes(), &middle.map(u16::to_le_bytes).concat(), &menu.to_le_bytes(), &name.to_le_bytes()]);
        let [class_extra, window_extra, instance, icon, cursor, background] = middle.map(u32::from);
        prop_assert_eq!(WindowClass::read(&class), WindowClass { style: u32::from(style), procedure, class_extra, window_extra, instance, icon, cursor, background, menu, name });
    }

    /// 書いた MSG は読み戻せる。位置は 16 ビットに収まる端に寄る。
    #[test]
    fn a_message_survives_the_trip(hwnd: u16, number: u16, word: u16, long: u32, time: u32, x: i32, y: i32) {
        let thin = Thin { message: number, word, long };
        let place = [x, y].map(i32::cast_unsigned);
        let bytes: [u8; MESSAGE_THIN] = *message(Posted { hwnd, time, place }, thin).first_chunk().unwrap();
        let near = [x, y].map(|value| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)).cast_unsigned());
        prop_assert_eq!(thin_message(&bytes), (Posted { hwnd, time, place: near }, thin));
    }

    /// 写すのは終わりの 0 まで、場所の大きさまで。
    #[test]
    fn filled_text_stays_in_its_room(len: u16, high: u16, room in 0_u32..0x2_0000) {
        let value = u32::from_le_bytes([len.to_le_bytes(), high.to_le_bytes()].concat()[..].try_into().unwrap());
        let copied = Filled { value, room }.copied();
        prop_assert!(copied <= room);
        prop_assert!(copied == room || copied.checked_sub(1) == Some(u32::from(len)));
    }

    /// 時・分・秒・100 分の 1 秒は、一バイトずつに分かれる。
    #[test]
    fn a_clock_packs_into_two_words(hour in 0_u8..24, minute in 0_u8..60, second in 0_u8..60, millisecond in 0_u16..1000) {
        let (cx, dx) = Clock { hour: u16::from(hour), minute: u16::from(minute), second: u16::from(second), millisecond }.dos();
        prop_assert_eq!(cx.to_be_bytes(), [hour, minute]);
        let [top, hundredths] = dx.to_be_bytes();
        prop_assert_eq!(top, second);
        prop_assert_eq!(u16::from(hundredths), millisecond.checked_div(10).unwrap());
    }
}
