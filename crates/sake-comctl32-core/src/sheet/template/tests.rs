//! 枠のひな形を、DLGTEMPLATE の読み方で読み戻す。

use proptest::prelude::*;

use super::{frame, head, page_style, restyle, without_tab, kept, wizard};

fn words(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes).collect()
}

/// `at` から 0 で終わる文字を読む (読んだ文字と、次の位置)。
fn name(all: &[u16], at: usize) -> (Vec<u16>, usize) {
    let text: Vec<u16> = all.iter().skip(at).copied().take_while(|&unit| unit != 0).collect();
    let next = at.saturating_add(text.len()).saturating_add(1);
    (text, next)
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn the_template_reads_back() {
    let all = words(&frame(true));
    assert_eq!(all[..9], [0x20C4, 0x90C8, 0, 0, 5, 20, 20, 220, 140]);
    assert_eq!(all[9..13], [0, 0, 0, 8]);
    let (face, mut at) = name(&all, 13);
    assert_eq!(face, units("MS Shell Dlg"));
    let mut found = Vec::new();
    for _ in 0..5 {
        // 4 バイトの境 (語の番号が偶数)。
        at = at.next_multiple_of(2);
        let style = u32::from(all[at]) | u32::from(all[at + 1]) << 16;
        let place = [all[at + 4], all[at + 5], all[at + 6], all[at + 7]];
        let id = all[at + 8];
        let (class, next) = if all[at + 9] == 0xFFFF { (vec![all[at + 10]], at + 11) } else { name(&all, at + 9) };
        let (text, next) = name(&all, next);
        assert_eq!(all[next], 0);
        at = next + 1;
        found.push((style, place, id, class, text));
    }
    assert_eq!(at, all.len());
    // Windows 実機の template の行 (guest/sheet.h の記録)。
    let button = |style, x, id, text| (style, [x, 122, 50, 14], id, vec![0x0080], units(text));
    assert_eq!(found, vec![
        button(0x5003_0001, 4, 1, "OK"),
        button(0x5001_0000, 58, 2, "Cancel"),
        button(0x5801_0000, 112, 12321, "&Apply"),
        button(0x5003_0000, 166, 9, "Help"),
        (0x5003_0200, [4, 4, 212, 114], 12320, units("SysTabControl32"), Vec::new()),
    ]);
}

proptest! {
    #[test]
    fn the_tab_is_cut(at in 0usize..4096, flip in 1u8..) {
        let whole = frame(true);
        let cut = without_tab(&whole).unwrap();
        prop_assert_eq!(words(&cut)[4], 4);
        prop_assert!(cut.len() < whole.len());
        // 部品の一バイトでも違えば受けない。
        let mut changed = whole.clone();
        let place = 52usize.saturating_add(at.checked_rem(changed.len().saturating_sub(52)).unwrap_or(0));
        if let Some(byte) = changed.get_mut(place) {
            *byte ^= flip;
        }
        prop_assert_eq!(without_tab(&changed), None);
    }
}

proptest! {
    #[test]
    fn a_page_becomes_a_child(style in any::<u32>()) {
        let found = page_style(style);
        prop_assert_eq!(found & 0x4001_0400, 0x4001_0400);
        prop_assert_eq!(found & 0x98CC_0088, 0);
        prop_assert_eq!(found & !0x4001_0400, style & !0x98CC_0088 & !0x4001_0400);
        prop_assert_eq!(page_style(found), found);
        prop_assert_eq!(page_style(0x4800_0044), 0x4001_0444);
    }

    #[test]
    fn both_heads_are_told_apart(start in proptest::collection::vec(any::<u8>(), 0..40)) {
        let found = head(&start);
        prop_assert_eq!(found.is_some(), start.len() >= 4);
        if let Some(found) = found {
            let extended = start.starts_with(&[1, 0, 0xFF, 0xFF]);
            prop_assert_eq!((found.style_at, found.size_at, found.menu_at), if extended { (12, 22, 26) } else { (0, 14, 18) });
        }
    }

    #[test]
    fn only_the_style_is_rewritten(bytes in proptest::collection::vec(any::<u8>(), 26..60)) {
        let mut copy = bytes.clone();
        prop_assert_eq!(restyle(&mut copy), Some(()));
        let at = if bytes.starts_with(&[1, 0, 0xFF, 0xFF]) { 12_usize } else { 0 };
        let changed = copy.iter().zip(&bytes).enumerate().filter(|(_, (new, old))| new != old).all(|(index, _)| (at..at.saturating_add(4)).contains(&index));
        prop_assert!(changed);
    }

    #[test]
    fn a_wizard_frame_keeps_its_items(at in 0usize..600, change in 1u8..=255) {
        let whole = wizard();
        prop_assert_eq!(kept(&whole), Some(whole.clone()));
        prop_assert_eq!(kept(whole.get(..whole.len().saturating_sub(1)).unwrap_or_default()), None);
        let mut copy = whole.clone();
        let Some(byte) = copy.get_mut(at) else { return Ok(()) };
        *byte = byte.wrapping_add(change);
        // 見出しの様式や位置は呼び返しが書き換えられる。部品の数と部品は変えられない。
        prop_assert_eq!(kept(&copy).is_some(), at < 52 && at != 8);
    }
}

proptest! {
    #[test]
    fn a_modeless_frame_is_shown_later(style: u32) {
        let hidden = super::hidden_style(style);
        prop_assert_eq!(hidden & 0x1000_0000, 0);
        prop_assert_eq!(hidden | style, style);
        prop_assert_eq!(hidden | style & 0x1000_0000, style);
    }
}
