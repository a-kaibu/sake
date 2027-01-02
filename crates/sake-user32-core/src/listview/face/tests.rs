use proptest::prelude::*;
use sake_geom::{Rect, Size};

use super::*;
use sake_raster::gdi::region::Area;

proptest! {
    #[test]
    fn a_header_prepaint_names_the_header(header: u32, dc: u32, width: u32, height: u32) {
        let words = super::header_prepaint(super::HeaderCanvas { header, dc, client: sake_geom::Size { width, height } });
        prop_assert_eq!(words, [header, 0, 0xFFFF_FFF4, 1, dc, 0, 0, width, height, 0, 0, 0]);
    }

    #[test]
    fn only_reading_keeps_the_picture(message in 0u32..0x2000) {
        let changes = [0x000B, 0x0030, 0x0201, 0x1003, 0x1006, 0x1008, 0x100F, 0x101B, 0x101E, 0x102B, 0x1036, 0x104C, 0x104D];
        if changes.contains(&message) {
            prop_assert!(!keeps_picture(message));
        }
        if matches!(message, 0x0005 | 0x000F | 0x0014 | 0x1004) {
            prop_assert!(keeps_picture(message));
        }
    }

    #[test]
    fn a_header_is_four_pixels_taller_than_the_text(height in -100i32..100) {
        prop_assert_eq!(header_height(height), height.unsigned_abs().saturating_add(4));
    }

    #[test]
    fn a_header_lies_along_the_top_of_the_client(left in -100i32..100, top in -100i32..100, width in 0i32..500, height in 0u32..40) {
        let client = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(200) };
        let header = header_rect(client, height);
        prop_assert_eq!((header.left, header.top, header.right), (left, top, left.saturating_add(width)));
        prop_assert_eq!(header.bottom, top.saturating_add_unsigned(height));
    }

    #[test]
    fn a_laid_header_shows_buttons(style in any::<u32>()) {
        let laid = laid_style(style);
        prop_assert_eq!(laid & 0x000A, 0x0002);
        prop_assert_eq!(laid & !0x000A, style & !0x000A);
    }

    #[test]
    fn a_cut_heading_is_clipped_to_its_face(column in 12u32..100, extent in 0u32..120, format in 0u32..4, cut: bool) {
        prop_assert_eq!(heading_room(column), i64::from(column).saturating_sub(12));
        let headings = [Heading { width: column, format, text: b"x", extent, cut }];
        let ops = heading_ops::<u32>(Size { width: 200, height: 17 }, &headings, 13);
        prop_assert_eq!(ops.is_some(), format <= 2);
        let Some(ops) = ops else { return Ok(()) };
        let clips: Vec<&Draw<u32>> = ops.iter().filter(|op| matches!(op, Draw::Within(_))).collect();
        prop_assert_eq!(clips.len(), if cut { 2 } else { 0 });
        let at = ops.iter().find_map(|op| if let Draw::Text(at, ..) = op { Some(at.x) } else { None });
        if cut || format == 0 {
            prop_assert_eq!(at, Some(6));
        }
    }

    #[test]
    fn the_faces_cover_the_header(widths in proptest::collection::vec(1u32..90, 0..4), width in 1u32..300) {
        let headings: Vec<Heading<'_>> = widths.iter().map(|&width| Heading { width, format: 0, text: b"", extent: 0, cut: false }).collect();
        let ops = heading_ops::<u32>(Size { width, height: 17 }, &headings, 13);
        let total: u32 = widths.iter().sum();
        let faces = widths.len().saturating_add(usize::from(total < width));
        prop_assert_eq!(ops.map(|ops| ops.len()), Some(faces.saturating_mul(9)));
    }

    #[test]
    fn a_prepaint_names_the_dc_and_the_area_below_the_header(dc in any::<u32>(), width in 0u32..500, height in 0u32..500, header in 0u32..30) {
        let list = Sender { hwnd: 7, id: 3, unicode: false, rows: &[] };
        let bytes = prepaint_bytes(&list, Canvas { dc, client: Size { width, height }, header, update: Area { left: 0, top: 0, right: i64::from(width), bottom: i64::from(height) } });
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
        prop_assert_eq!(words.len(), CUSTOM_WORDS);
        prop_assert_eq!(&words[..9], &[7, 3, NM_CUSTOMDRAW, PREPAINT, dc, 0, header, width, height][..]);
    }

    #[test]
    fn an_empty_text_question_has_room_for_eighty_characters(unicode in any::<bool>()) {
        let list = Sender { hwnd: 7, id: 3, unicode, rows: &[] };
        let unit = if unicode { 2 } else { 1 };
        prop_assert_eq!(empty_text_bytes(&list).len(), EMPTY_TEXT.saturating_add(80_usize.saturating_mul(unit)));
    }
}

/// WM_SIZE は画面に出した一覧も受ける (見出しは WM_WINDOWPOSCHANGED で置き直す。Windows 実機 guest/listgrow.golden)。
#[test]
fn a_resize_keeps_the_picture() {
    assert!(keeps_picture(0x0005));
}
