//! ダイアログの雛形の変換の性質。

use proptest::prelude::*;

use super::widened;
use crate::testing::Latin;

/// コントロールの欄。
#[derive(Clone, Debug)]
struct Control {
    place: [u16; 5],
    style: u32,
    class: u8,
    text: Vec<u8>,
    extra: Vec<u8>,
}

fn units(text: &[u8]) -> Vec<u8> {
    text.iter().map(|byte| u16::from(*byte)).chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// NE の雛形と、その PE の形。
fn both(style: u32, title: &[u8], controls: &[Control]) -> (Vec<u8>, Vec<u8>) {
    let count = u8::try_from(controls.len()).unwrap_or(u8::MAX);
    let mut narrow = style.to_le_bytes().to_vec();
    narrow.push(count);
    narrow.extend([1_u16, 2, 3, 4].into_iter().flat_map(u16::to_le_bytes));
    narrow.extend([0, 0]);
    narrow.extend_from_slice(title);
    narrow.push(0);
    let mut wide = style.to_le_bytes().to_vec();
    wide.extend(0_u32.to_le_bytes());
    wide.extend(u16::from(count).to_le_bytes());
    wide.extend([1_u16, 2, 3, 4, 0, 0].into_iter().flat_map(u16::to_le_bytes));
    wide.extend(units(title));
    if style & 0x40 != 0 {
        narrow.extend(8_u16.to_le_bytes());
        narrow.extend(b"Helv\0");
        wide.extend(8_u16.to_le_bytes());
        wide.extend(units(b"Helv"));
    }
    for control in controls {
        narrow.extend(control.place.into_iter().flat_map(u16::to_le_bytes));
        narrow.extend(control.style.to_le_bytes());
        narrow.push(control.class);
        narrow.extend_from_slice(&control.text);
        narrow.push(0);
        narrow.push(u8::try_from(control.extra.len()).unwrap_or(u8::MAX));
        narrow.extend_from_slice(&control.extra);
        while !wide.len().is_multiple_of(4) {
            wide.push(0);
        }
        wide.extend(control.style.to_le_bytes());
        wide.extend(0_u32.to_le_bytes());
        wide.extend(control.place.into_iter().flat_map(u16::to_le_bytes));
        wide.extend([0xFFFF_u16, u16::from(control.class)].into_iter().flat_map(u16::to_le_bytes));
        wide.extend(units(&control.text));
        wide.extend(u16::try_from(control.extra.len()).unwrap_or(u16::MAX).to_le_bytes());
        wide.extend_from_slice(&control.extra);
    }
    (narrow, wide)
}

#[test]
fn a_dialog_keeps_its_controls() {
    let button = Control { place: [10, 20, 40, 14, 1], style: 0x5001_0001, class: 0x80, text: b"OK".to_vec(), extra: Vec::new() };
    let (narrow, wide) = both(0x80C8_00C0, b"About", &[button]);
    assert_eq!(widened(&narrow, &Latin), Some(wide));
    // 番号の題名の項目 (アイコンの静的コントロール)。
    let mut icon = 0_u32.to_le_bytes().to_vec();
    icon.push(1);
    icon.extend([0_u8; 8]);
    icon.extend([0, 0, 0]);
    icon.extend([0_u8; 8]);
    icon.extend(5_u16.to_le_bytes());
    icon.extend(3_u32.to_le_bytes());
    icon.extend([0x82, 0xFF, 7, 0, 0]);
    let out = widened(&icon, &Latin).expect("変えられる雛形");
    assert!(out.ends_with(&[0xFF, 0xFF, 0x82, 0, 0xFF, 0xFF, 7, 0, 0, 0]));
    assert_eq!(widened(&narrow[..narrow.len().saturating_sub(1)], &Latin), None);
}

proptest! {
    /// どの形の雛形も、同じ欄の PE の形になる。
    #[test]
    fn dialogs_of_any_shape_are_widened(
        style in any::<u32>(),
        title in "[ -~]{0,12}",
        controls in prop::collection::vec((any::<[u16; 5]>(), any::<u32>(), 0x80..0x86_u8, "[ -~]{0,8}", prop::collection::vec(any::<u8>(), 0..6)), 0..6),
    ) {
        let controls: Vec<Control> = controls.into_iter().map(|(place, style, class, text, extra)| Control { place, style, class, text: text.into_bytes(), extra }).collect();
        let (narrow, wide) = both(style, title.as_bytes(), &controls);
        prop_assert_eq!(widened(&narrow, &Latin), Some(wide));
    }
}
